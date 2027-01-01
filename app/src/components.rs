//! Shared components: EditField (contenteditable, no iOS
//! accessory-bar form fields) and Onboarding (sign-up / recovery).

use leptos::prelude::*;
use std::rc::Rc;
use wasm_bindgen::JsCast;

/// v18: shared text entry as contenteditable div — NO form
/// controls anywhere in the DOM, so iOS shows no ^ v ✓ form
/// accessory pill on any screen (composer, search, sign-up,
/// recovery, profile, invite, group). Plain-text paste,
/// placeholder, Enter blurs single-line fields.
#[component]
pub(crate) fn EditField(
    value: ReadSignal<String>,
    set_value: WriteSignal<String>,
    placeholder: &'static str,
    #[prop(optional)] class: &'static str,
    #[prop(optional)] multiline: bool,
    #[prop(optional)] autocap: &'static str,
    #[prop(optional)] style: &'static str,
    #[prop(optional)] id: &'static str,
    #[prop(optional)] on_change: Option<Rc<dyn Fn()>>,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Div>::new();
    // Sync external changes (clear search, prefilled name) into
    // the DOM when the field is not being typed in.
    Effect::new(move |_| {
        let v = value.get();
        if let Some(el) = node.get() {
            let focused = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.active_element())
                .map(|a| a == *el.as_ref())
                .unwrap_or(false);
            if (!focused || v.is_empty()) && el.inner_text() != v {
                el.set_text_content(Some(&v));
            }
        }
    });
    view! {
        <div node_ref=node id=id class=format!("edit-field {class}")
            class:is-empty=move || value.get().is_empty()
            style=style
            contenteditable="true" role="textbox"
            aria-multiline=if multiline { "true" } else { "false" }
            aria-label=placeholder
            data-placeholder=placeholder
            autocapitalize=if autocap.is_empty() { "sentences" } else { autocap }
            spellcheck="false"
            on:input=move |ev| {
                let text = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
                    .map(|e| e.inner_text()).unwrap_or_default();
                let text = if text == "\n" { String::new() } else { text };
                set_value.set(text);
                if let Some(cb) = &on_change { cb(); }
            }
            on:paste=move |ev| {
                ev.prevent_default();
                let _ = js_sys::eval("var t=(event.clipboardData||window.clipboardData).getData('text/plain');document.execCommand('insertText',false,t);");
            }
            on:keydown=move |ev| {
                if ev.key() == "Enter" && !multiline {
                    ev.prevent_default();
                    if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok()) {
                        let _ = el.blur();
                    }
                }
            }></div>
    }
}

/// Shared Signal-style line icon (own SVG paths, no emoji).
/// Used everywhere an action/state icon is needed so the UI
/// reads as one system.
pub(crate) fn line_icon(name: &str) -> AnyView {
    let d = match name {
        "pin" => "M9 4h6l-1 7 3 3H7l3-3-1-7Zm3 10v7",
        "archive" => "M4 5h16v4H4zM5 9v10h14V9M10 13h4",
        "mute" => "M18 16H6c1.5-1.5 2-3 2-6a4 4 0 0 1 8 0c0 3 .5 4.5 2 6ZM10 19a2 2 0 0 0 4 0M4 4l16 16",
        "bell" => "M18 16H6c1.5-1.5 2-3 2-6a4 4 0 0 1 8 0c0 3 .5 4.5 2 6ZM10 19a2 2 0 0 0 4 0",
        "group" => "M8.5 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20c.8-3.2 3-4.5 6-4.5s5.2 1.3 6 4.5M16 4.6a3.5 3.5 0 0 1 0 6.3M17.5 15.7c2 .4 3.4 1.7 4 4.3",
        "note" => "M6 3h9l4 4v14H6zM15 3v4h4M9 12h6M9 16h6",
        "mail" => "M4 6h16v12H4zM4 7l8 6 8-6",
        "reply" => "M9 10 4 15l5 5M4 15h9a7 7 0 0 1 7 7v1",
        "forward" => "m15 10 5 5-5 5M20 15h-9a7 7 0 0 0-7 7v1",
        "copy" => "M9 9h11v11H9zM5 15H4V4h11v1",
        "info" => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 11v6M12 7.5h.01",
        "trash" => "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6",
        "edit" => "M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z",
        "shield" => "M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6zM9 12l2 2 4-4",
        "search" => "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm10 3-4.3-4.3",
        "camera" => "M4 8h3l2-2.5h6L17 8h3a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V9a1 1 0 0 1 1-1zM12 17a3.6 3.6 0 1 0 0-7.2 3.6 3.6 0 0 0 0 7.2Z",
        "photo" => "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M9 9h.01",
        "gif" => "M4 5h16v14H4zM8 15V9h3M8 12h2.5M14 15V9M17.5 9H20M20 9v3h-2.5",
        "mic" => "M12 15a3 3 0 0 0 3-3V6a3 3 0 1 0-6 0v6a3 3 0 0 0 3 3ZM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21",
        "sticker" => "M5 4h14v11l-5 5H5zM19 15h-5v5",
        "eye" => "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12ZM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
        "eye-off" => "M4 4l16 16M9.9 6.2A9.8 9.8 0 0 1 12 6c6 0 9.5 6 9.5 6a17 17 0 0 1-3 3.5M6 8A16.6 16.6 0 0 0 2.5 12S6 18 12 18c1.2 0 2.3-.2 3.3-.6",
        "timer" => "M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM12 9v4l3 2M9.5 2.5h5",
        "lock" => "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v10H6zM12 15v3",
        "check" => "m5 13 4 4L19 7",
        "x" => "M6 6l12 12M18 6 6 18",
        "star" => "m12 3.5 2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8L3.5 9.7l5.9-.9Z",
        "clock" => "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 7v5l3 2",
        "upload" => "M12 16V4M7 9l5-5 5 5M5 20h14",
        "key" => "M14 10a4 4 0 1 0-4 4c.5 0 1-.1 1.4-.3L20 22l2-2-3-3 2-2-3.5-3.5A4 4 0 0 0 14 10Z",
        "moon" => "M20 15A8.5 8.5 0 1 1 9 4a7 7 0 0 0 11 11Z",
        "play" => "M7 4.5v15l13-7.5Z",
        "warn" => "M12 4 2.5 20h19ZM12 10v5M12 17.5h.01",
        "attach" => "m20 12.5-8.5 8.5a5.3 5.3 0 0 1-7.5-7.5L12.5 5a3.5 3.5 0 0 1 5 5L9 18.5a1.8 1.8 0 0 1-2.5-2.5L14 8.5",
        _ => "M12 12h.01",
    };
    view! {
        <svg class="line-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d=d />
        </svg>
    }
    .into_any()
}
