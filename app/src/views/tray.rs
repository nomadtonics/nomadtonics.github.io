//! WhatsApp-style sticker/GIF tray.

use crate::components::{line_icon, EditField};
use crate::context::Ui;
use leptos::prelude::*;
use leptos::task::spawn_local;
use nocturne_applogic::incoming::*;
use nocturne_applogic::state::*;
use nocturne_applogic::stickers;
use std::rc::Rc;

#[component]
pub(crate) fn Tray(ui: Ui) -> impl IntoView {
    let Ui {
        active: _,
        status: _,
        set_notice,
        search: _,
        tray_open,
        set_tray_open,
        tray_tab,
        set_tray_tab,
        tray_query,
        set_tray_query,
        tray_chip,
        set_tray_chip,
        sticker_view,
        set_sticker_view,
        sticker_recents,
        sticker_favs,
        set_sticker_favs,
        custom_stickers,
        set_custom_stickers,
        show_create,
        set_show_create,
        create_text,
        set_create_text,
        create_style,
        set_create_style,
        create_colour,
        set_create_colour,
        create_bg,
        set_create_bg,
        gif_results,
        gif_status,
        gif_loaded,
        tray_drag_y,
        set_tray_drag_y,
        gsticker_results,
        gsticker_status,
        gsticker_loaded,
        load_gifs,
        load_gstickers,
        send_media,
        save_custom,
        ..
    } = ui;
    view! {
                {move || tray_open.get().then(|| {
                    let on_search = {
                        let load = load_gifs;
                        let load_stickers = load_gstickers;
                        Rc::new(move || {
                            let q = tray_query.get_untracked();
                            spawn_local(async move {
                                sleep_ms(500).await;
                                if tray_query.get_untracked() == q {
                                    if tray_tab.get_untracked() == "gif" {
                                        load.with_value(|f| f(q));
                                    } else {
                                        set_sticker_view.set("giphy".into());
                                        load_stickers.with_value(|f| f(q));
                                    }
                                }
                            });
                        }) as Rc<dyn Fn()>
                    };
                    view! {
                    <div class="tray">
                        <div class="tray-handle" aria-hidden="true"
                            on:pointerdown=move |ev| set_tray_drag_y.set(ev.client_y() as f64)
                            on:pointerup=move |ev| {
                                if (ev.client_y() as f64) - tray_drag_y.get_untracked() > 40.0 {
                                    set_tray_open.set(false);
                                }
                            }></div>
                        <div class="tray-top">
                            <div class="tray-segment" role="tablist" aria-label="Stickers or GIFs">
                                <button class="tray-seg" class:active=move || tray_tab.get() == "gif"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click={
                                        let load = load_gifs;
                                        move |_| {
                                            set_tray_tab.set("gif".into());
                                            set_show_create.set(false);
                                            if !gif_loaded.get_untracked() {
                                                let term = if tray_query.get_untracked().trim().is_empty() {
                                                    tray_chip.get_untracked()
                                                } else { tray_query.get_untracked() };
                                                load.with_value(|f| f(term));
                                            }
                                        }
                                    }>"GIF"</button>
                                <button class="tray-seg" class:active=move || tray_tab.get() == "sticker"
                                    aria-label="Stickers"
                                    on:pointerdown=move |ev| ev.prevent_default()
                                    on:click={
                                        let load = load_gstickers;
                                        move |_| {
                                            set_tray_tab.set("sticker".into());
                                            if !gsticker_loaded.get_untracked() {
                                                let term = if tray_query.get_untracked().trim().is_empty() {
                                                    tray_chip.get_untracked()
                                                } else { tray_query.get_untracked() };
                                                load.with_value(|f| f(term));
                                            }
                                        }
                                    }>
                                    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3.5" y="3.5" width="17" height="17" rx="5"/><path d="M3.5 15.5c4 0 5-1 5-5"/></svg>
                                </button>
                            </div>
                            <button class="tray-close" aria-label="Close tray"
                                on:pointerdown=move |ev| ev.prevent_default()
                                on:click=move |_| set_tray_open.set(false)>"✕"</button>
                        </div>
                        <div class="tray-searchrow">
                            <div class="tray-search">
                                <span class="tray-search-ic">{line_icon("search")}</span>
                                <EditField value=tray_query set_value=set_tray_query
                                    placeholder="Search" autocap="none" on_change=on_search />
                            </div>
                            {["Hi", "Haha", "Love", "Sad", "Wow", "Thanks"].into_iter().map(|chip| {
                                let load = load_gifs;
                                let load_stickers = load_gstickers;
                                view! {
                                    <button class="tray-chip"
                                        class:active=move || tray_chip.get().eq_ignore_ascii_case(chip)
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            let next = if tray_chip.get_untracked().eq_ignore_ascii_case(chip) {
                                                String::new()
                                            } else { chip.to_string() };
                                            set_tray_chip.set(next.clone());
                                            if tray_tab.get_untracked() == "gif" {
                                                load.with_value(|f| f(next));
                                            } else {
                                                set_sticker_view.set("giphy".into());
                                                load_stickers.with_value(|f| f(next));
                                            }
                                        }>{chip}</button>
                                }
                            }).collect_view()}
                        </div>
                        {move || (tray_tab.get() == "sticker" && show_create.get()).then(|| {
                            view! {
                            <div class="create-panel">
                                <div class="create-head">
                                    <button class="tray-chip" on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_show_create.set(false)>"‹ Back"</button>
                                    <b>"Create sticker"</b>
                                </div>
                                <img class="create-preview" alt="Sticker preview"
                                    src=move || stickers::text_sticker_payload(
                                        &create_text.get(), create_style.get(),
                                        create_colour.get(), create_bg.get())
                                        .trim_start_matches("sticker:").to_string() />
                                <div class="create-field">
                                    <EditField value=create_text set_value=set_create_text
                                        placeholder="Type something fun…" />
                                </div>
                                <div class="create-row">
                                    {stickers::TEXT_STYLES.iter().enumerate().map(|(i, (name, _, _, _))| view! {
                                        <button class="tray-chip" class:active=move || create_style.get() == i
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_style.set(i)>{*name}</button>
                                    }).collect_view()}
                                </div>
                                <div class="create-row">
                                    <span class="create-label">"Text"</span>
                                    {stickers::TEXT_COLOURS.iter().enumerate().map(|(i, c)| view! {
                                        <button class="colour-dot" class:active=move || create_colour.get() == i
                                            style=format!("background:{c}") aria-label="Text colour"
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_colour.set(i)></button>
                                    }).collect_view()}
                                </div>
                                <div class="create-row">
                                    <span class="create-label">"Back"</span>
                                    {stickers::TEXT_BGS.iter().enumerate().map(|(i, c)| view! {
                                        <button class="colour-dot" class:active=move || create_bg.get() == i
                                            style=format!("background:{c}") aria-label="Background colour"
                                            on:pointerdown=move |ev| ev.prevent_default()
                                            on:click=move |_| set_create_bg.set(i)></button>
                                    }).collect_view()}
                                </div>
                                <div class="create-actions">
                                    <button class="tray-chip"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| pick_sticker_photo()>{line_icon("camera")}" From photo"</button>
                                    <button class="tray-chip"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click={
                                            move |_| {
                                                let payload = stickers::text_sticker_payload(
                                                    &create_text.get_untracked(), create_style.get_untracked(),
                                                    create_colour.get_untracked(), create_bg.get_untracked());
                                                save_custom.with_value(|f| f(payload));
                                                set_show_create.set(false);
                                                set_sticker_view.set("mine".into());
                                                set_notice.set("Sticker saved ✓".into());
                                            }
                                        }>"Save sticker"</button>
                                    <button class="tray-chip create-send"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            let payload = stickers::text_sticker_payload(
                                                &create_text.get_untracked(), create_style.get_untracked(),
                                                create_colour.get_untracked(), create_bg.get_untracked());
                                            save_custom.with_value(|f| f(payload.clone()));
                                            set_show_create.set(false);
                                            send_media.with_value(|f| f(payload));
                                        }>"Send"</button>
                                </div>
                            </div>
                            }
                        })}
                        {move || (tray_tab.get() == "sticker" && !show_create.get()
                            && sticker_view.get() == "giphy").then(|| view! {
                            <div class="gsticker-section">
                                {move || {
                                    let status = gsticker_status.get();
                                    let text = match status.as_str() {
                                        "" => if gsticker_results.get().is_empty() {
                                            "No stickers found — try another search.".to_string()
                                        } else { String::new() },
                                        "loading" => "Loading stickers…".to_string(),
                                        "not-configured" => "Sticker search isn't set up on the relay yet — create your own, or check recents/favourites below.".to_string(),
                                        other => other.to_string(),
                                    };
                                    (!text.is_empty()).then(|| view! {
                                        <div class="tray-status">{text}</div>
                                    })
                                }}
                                <div class="tray-grid sticker-tray-grid gsticker-grid">
                                    <button class="create-tile"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_show_create.set(true)>
                                        <span class="create-plus">"＋"</span>
                                        <span>"Create sticker"</span>
                                    </button>
                                    {gsticker_results.get().into_iter().map(|g| {
                                        let send_url = format!("{}{}", relay(), g.url);
                                        let preview = format!("{}{}", relay(), g.preview);
                                        view! {
                                            <button class="sticker-btn gsticker-btn" aria-label=g.title.clone()
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| send_remote_media(&send_url, "sticker")>
                                                <img src=preview alt=g.title.clone() loading="lazy" width=g.width height=g.height />
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        })}
                        {move || (tray_tab.get() == "sticker" && !show_create.get()
                            && sticker_view.get() != "giphy").then(|| {
                            view! {
                            <div class="tray-grid sticker-tray-grid">
                                {move || {
                                    let view_name = sticker_view.get();
                                    let q = tray_query.get().trim().to_lowercase();
                                    let term = if q.is_empty() {
                                        tray_chip.get().to_lowercase()
                                    } else { q };
                                    let favs = sticker_favs.get();
                                    let payload_matches = |p: &String| {
                                        term.is_empty() || p.to_lowercase().contains(&term)
                                    };
                                    let items: Vec<String> = match view_name.as_str() {
                                        "recents" => sticker_recents
                                            .get()
                                            .into_iter()
                                            .filter(payload_matches)
                                            .collect(),
                                        "favs" => favs
                                            .iter()
                                            .filter(|&x| payload_matches(x))
                                            .cloned()
                                            .collect(),
                                        _ => custom_stickers
                                            .get()
                                            .into_iter()
                                            .filter(payload_matches)
                                            .collect(),
                                    };
                                    let show_create_tile = term.is_empty()
                                        && view_name == "mine";
                                    let empty_text = if !items.is_empty() || show_create_tile {
                                        String::new()
                                    } else {
                                        match view_name.as_str() {
                                            "recents" => "No recent stickers yet — send one and it lands here.".to_string(),
                                            "favs" => "No favourites yet — tap the star on a sticker.".to_string(),
                                            _ => "No stickers of your own yet — create one.".to_string(),
                                        }
                                    };
                                    view! {
                                        {show_create_tile.then(|| view! {
                                            <button class="create-tile"
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| set_show_create.set(true)>
                                                <span class="create-plus">"＋"</span>
                                                <span>"Create sticker"</span>
                                            </button>
                                        })}
                                        {items.into_iter().map(|payload| {
                                            let preview = payload.trim_start_matches("sticker:").to_string();
                                            let is_fav = favs.contains(&payload);
                                            let payload_send = payload.clone();
                                            let payload_fav = payload.clone();
                                            view! {
                                                <div class="sticker-cell">
                                                    <button class="sticker-btn" aria-label="Send sticker"
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| send_media.with_value(|f| f(payload_send.clone()))>
                                                        <img src=preview alt="Sticker" />
                                                    </button>
                                                    <button class="sticker-star" class:on=is_fav
                                                        aria-label="Favourite sticker"
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| {
                                                            set_sticker_favs.update(|list| {
                                                                if list.contains(&payload_fav) {
                                                                    list.retain(|p| p != &payload_fav);
                                                                } else {
                                                                    list.insert(0, payload_fav.clone());
                                                                    list.truncate(60);
                                                                }
                                                                save_string_list("nocturne.rust.sticker.favs", list);
                                                            });
                                                        }>{line_icon("star")}</button>
                                                </div>
                                            }
                                        }).collect_view()}
                                        {(!empty_text.is_empty()).then(|| view! {
                                            <div class="tray-empty">{empty_text}</div>
                                        })}
                                    }
                                }}
                            </div>
                            }
                        })}
                        {move || (tray_tab.get() == "gif").then(|| {
                            let _send_media = send_media;
                            view! {
                            <div class="tray-gif-area">
                                {move || {
                                    let status = gif_status.get();
                                    let text = match status.as_str() {
                                        "" => if gif_results.get().is_empty() && gif_loaded.get() {
                                            "No GIFs found — try another search, or upload your own.".to_string()
                                        } else { String::new() },
                                        "loading" => "Loading GIFs…".to_string(),
                                        "not-configured" => "GIF search isn't set up on the relay yet — you can still upload your own GIF.".to_string(),
                                        other => other.to_string(),
                                    };
                                    (!text.is_empty()).then(|| view! {
                                        <div class="tray-status">{text}</div>
                                    })
                                }}
                                {move || if !gif_results.get().is_empty() {
                                    view! {
                                        <div class="gif-masonry">
                                            {gif_results.get().into_iter().map(|g| {
                                                let send_url = format!("{}{}", relay(), g.url);
                                                let preview = format!("{}{}", relay(), g.preview);
                                                view! {
                                                    <button class="gif-cell" aria-label=g.title.clone()
                                                        on:pointerdown=move |ev| ev.prevent_default()
                                                        on:click=move |_| {
                                                            set_tray_open.set(false);
                                                            send_remote_media(&send_url, "gif");
                                                        }>
                                                        <img src=preview alt=g.title.clone() loading="lazy" width=g.width height=g.height />
                                                    </button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <div class="tray-grid gif-tray-grid">
                                            <button class="create-tile"
                                                on:pointerdown=move |ev| ev.prevent_default()
                                                on:click=move |_| pick_gif()>
                                                <span class="create-plus">{line_icon("upload")}</span>
                                                <span>"Upload GIF"</span>
                                            </button>
                                        </div>
                                    }.into_any()
                                }}
                            </div>
                            }
                        })}
                        {move || ((tray_tab.get() == "gif" && !gif_results.get().is_empty())
                            || (tray_tab.get() == "sticker" && sticker_view.get() == "giphy"
                                && !gsticker_results.get().is_empty()))
                            .then(|| view! {
                                <div class="tray-attrib">"Powered by GIPHY"</div>
                            })}
                        <div class="tray-bottom">
                            {move || if tray_tab.get() == "sticker" {
                                let load = load_gstickers;
                                view! {
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "giphy"
                                        aria-label="Giphy stickers" title="Giphy stickers"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| {
                                            set_sticker_view.set("giphy".into());
                                            if !gsticker_loaded.get_untracked() {
                                                load.with_value(|f| f(String::new()));
                                            }
                                        }>{line_icon("sticker")}</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "recents"
                                        aria-label="Recent stickers" title="Recents"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("recents".into())>{line_icon("clock")}</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "favs"
                                        aria-label="Favourite stickers" title="Favourites"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("favs".into())>{line_icon("star")}</button>
                                    <button class="tray-nav" class:active=move || sticker_view.get() == "mine"
                                        aria-label="My stickers" title="My stickers"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| set_sticker_view.set("mine".into())>{line_icon("edit")}</button>
                                }.into_any()
                            } else {
                                let load = load_gifs;
                                view! {
                                    {[("clock", ""), ("star", "haha"), ("eye", "love"),
                                      ("moon", "sad"), ("check", "thanks"), ("gif", "party")]
                                        .into_iter().map(|(icon, term)| {
                                            view! {
                                                <button class="tray-nav" aria-label=term
                                                    class:active=move || tray_chip.get().eq_ignore_ascii_case(term)
                                                        && (term.is_empty() == tray_chip.get().is_empty())
                                                    on:pointerdown=move |ev| ev.prevent_default()
                                                    on:click=move |_| {
                                                        set_tray_chip.set(term.to_string());
                                                        set_tray_query.set(String::new());
                                                        load.with_value(|f| f(term.to_string()));
                                                    }>{line_icon(icon)}</button>
                                            }
                                        }).collect_view()}
                                    <button class="tray-nav" aria-label="Upload GIF" title="Upload GIF"
                                        on:pointerdown=move |ev| ev.prevent_default()
                                        on:click=move |_| pick_gif()>{line_icon("upload")}</button>
                                }.into_any()
                            }}
                        </div>
                        <button class="custom-refresh" style="display:none" aria-hidden="true" tabindex="-1"
                            on:click=move |_| {
                                set_custom_stickers.set(load_string_list("nocturne.rust.sticker.custom"));
                                set_show_create.set(false);
                                set_sticker_view.set("mine".into());
                                set_notice.set("Sticker created ✓".into());
                            }></button>
                    </div>
                    }
                })}
    }
}
