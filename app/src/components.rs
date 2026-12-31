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
