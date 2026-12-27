//! Nocturne relay — a deliberately "dumb" Axum server.
//!
//! It stores only public identity bundles, one-time prekeys (public
//! halves, handed out once) and encrypted envelopes (ciphertext it
//! cannot read). No accounts, no registration: an identity exists the
//! moment a device generates its keys.
//!
//! It also serves the Nocturne web app at `/`, so one URL is the
//! whole system. Live delivery is over WebSocket
//! (`/v1/ws/:recipient_id`); HTTP polling remains as a fallback.
//!
//! Prototype notes: state is in-memory; persistence, rate limiting
//! and abuse controls are roadmap items.

use axum::{
    extract::DefaultBodyLimit,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};

const APP_HTML: &str = include_str!("../../../index.html");
const MANIFEST: &str = include_str!("../../../manifest.webmanifest");
const SERVICE_WORKER: &str = include_str!("../../../sw.js");
const ICON: &str = include_str!("../../../icon.svg");
const ICON_192_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAMAAAADACAIAAADdvvtQAAAEpElEQVR4nO3dTVIbMRRFYZHKjCoWwBSvjzWwhqyP7CUDUR1oMLj7Sk/v53yVSYgh7fbJk+xA++7+4bEBZ/1afQCIjYAgISBICAgSAoKEgCAhIEgICBICgoSAICEgSAgIEgKChIAgISBICAgSAoKEgCAhIEgICBICgoSAICEgSAgIEgKC5PfqA/Dl5fl1/5E/lyVHEkXpgD7nsr8B9fykXEA/RvP/ltRzgyoB3d5NI50jkgd0qJu3T6GeI3IGdKKbt0+knoOyBXQ6nUY9p+QJSEmnUc9ZSV5IpJ5Vwk8gMZ1GPZrAAenpNOqRRV3CqMeJeBNoSDoYJdgEGlgP42eISAFRj0NhAqIenwLsgdj0eOY9oOH1BBo/f18/3Peni8cjd72EVZ49u3q+/IgHfgOaUU+U8XOtFYcNOQ2Ies79qT2PAbFy6bcx4zGgGaKMn3DcBVR5/ETkK6BJ9TB+5nEUELMnIi8Bzasn1vi55dVCV68oegkIm+/7cFVPcxIQi9fOtUq81dM8BDS1nljr13ufW3FYT/P/n6mV+SxmZ/EEYvGKbmVAs+uJu34Fsn4PhNCWBcTilQMTCJI1ARmMHzZANphAkCwIiN1PJkwgSAgIEuuAbNYvdtBmmECQmAbE9jkfJhAkBASJXUCsXykxgSAhIEj4ltaEth+eN/imWKOA2ADZ2F13of92akYsYXksuaoQAUFCQJAQECQElMeSH4i2eBbGUzAzvRXLp/E5J1DxZJ8ul/7L4O/KGRDMEBAkBAQJAUGSNqDi+2gzaQOCDQKChIAgyRwQ2yADmQOCAQKCJHlArGKzJQ8IsxEQJBYBrb3YCqvYVEwgSEoExBCap0RAmKdKQAyhSaoEhEmMAvJw1UuG0Ay1JhANDVcrIAxXLiCG0FiG10h0sA3CcOUmUGMIDVUxoEZD49heqd7TKkZDQxSdQBjF/N16GEK5VJ9ANCSqHlCjIc2K90z1tIp1NHQaE+gNDZ2z6H3j/Q2hRkOnMIE+oKGjlgXkcwg1GjqICfSFl+dXMrrRyoDcDqGOhm6xeALRUHQsYT9gOfve+oCcD6GOhq65u394XH0MrcV5hELkbmn9BIqFFW3HywRqcYbQhmnUXAXUAjbUymfkK6AWs6GuZknuAmqRG+pKlWT0vvGlbP8Ahpc07yuf5nECtfhD6JpDD/y1k+CnnuY2oJa3IZGreprn14G8nSkPHJ4TvwE1l+drIZ9nw3VAzetZs+f2PPjdA+2U3RK5TafzPoE2zs/jJP7vdZiAWoSzOVaI+xspoBbknA4R5Z6G2QPtJN4SRUmnCzaBNrHO8u3C3a+oE2iTZhSFS6cLH1AXOqOg6XRRl7CduI9B3CPvkkygTaBRFD2dLltAnfOMcqTT5Qxo46qkTN1skge0WVhSym42VQLamJWUu5tNuYDeGx5TkWjeKx3QZ4eSKpjLZwQESZIXErEKAUFCQJAQECQEBAkBQUJAkBAQJAQECQFBQkCQEBAkBAQJAUFCQJAQECQEBAkBQUJAkBAQJAQECQFBQkCQEBAkBAQJAUFCQJAQECQEBAkBQUJAkBAQJAQECQFBQkCQEBAkBATJP6m/K+go18qGAAAAAElFTkSuQmCC";
const ICON_512_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAgAAAAIACAIAAAB7GkOtAAANhElEQVR4nO3dQXbc5BaFUfFWeqzFAOiS8TGGjIHxhbm8hkOISdmuUkn6771n7y6EOKA6n34pOL/8+tvvGwB5/rf6CwBgDQEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhPq0+guA03358+tdf9tfn8/+SqAUAWCIO1f+zR9u/ckjAPTz5Nb/959m+kklADRw7OK/+idbf4IJAEWdN/r//hTWn2wCQCEXjP63n8j0gwCw3GWj/+/PaP1h2zYBYJXrd//bz2v94R8CwHVWjf63n930w2sCwOnW7v63r8H6w08EgBNVmP7N+sMbBIDjFdn9F9Yf3iIAHMn0QyMCwAFK7f4L6w8fEgCeUnD6N+sP9xEAdqo5/Zv1h7sJAI8pu/svrD/cTwC4V/Hp36w/PEgA+Fj96d+sPzxOAHhPi+nfrD/s4g+F503WH2ZzAuCGLtO/WX94ggDwSqPp36w/PEcA+KbX9G/WH57mHQDbZv0hkhNAunbTv1l/OIgA5Oo4/Zv1h+N4BBTK+gNOAHGaTv9m/eFoTgBZrD/wnRNAir7TD5zECSBC9/V3+w9nEID5rD9wk0dAk3Wf/s36w5mcAMay/sD7BGCmAesPnM0joGnGTL/bfzibE8Ao1h+4nwDMYf2BhwjAEGPWH7iMdwDtDZt+t/9wGSeA3qw/sJsANGb9gWcIQFfD1h+4ngC0NG/93f7D9bwE7sf6U9bfX29cnH989t+3KAFoZt76M8DN3f/5rypBNb/8+tvvq78G7jVy/d3+t/b+9N8kA3V4B9CG9aeaHeu/+0dxBo+Aehi5/vT15Ii//HBHgeWcABqYuv5u/5s66hbeUWA5Aahu6voDywlAaYPX3+1/U8fetjsErCUAdVl/qjljrzVgIQEoavD6A0UIQEWz19/tf1Pn3ao7BKwiAOXMXn+gDgGoZfz6u/2HOgSgkPHrT19nP6XxFGgJAagiYf3d/kMpAlBCwvoD1QgAF3H7D9UIwHpu/4ElBGCxkPV3+w8FCcBKIesP1CQAy+Ssv9v/Ac7+3v3+bIAlBAAglACs4fYfWE4AFshZfyY57ymN5z+rCMDVrD9QhABwIs9/hjnjVt3t/0ICcCm3/3R37F5b/7UE4Dpp6+/2H4oTgIukrT+DHXXb7vZ/uU+rvwBmcvs/28t27/4m/qa/CCeAK7j9Z6R9O27963ACOJ31Z7CHjgKmvxoB4Hie/6T5vuw3S2D3yxKAc7n9J4qt78U7gBNZf6AyAeBgnv9AFwJwFrf/QHECABBKAE4Re/vv+Q80IgDHi11/oBcBAAglAAdLvv33/Ad6EQCAUAJwpOTbf6AdAQAIJQCHCb/99wIA2hGAY4SvP9CRAACEEoADuP33/Ac6EgCAUALwLLf/QFMCABBKAJ7i9h/oSwB4ljfA0JQAAIQSgP08/wFaEwCAUAKwk9t/oDsB4CneAENfArCH239gAAEACCUAAKEE4GGe/wAzCABAKAF4jNv/H/ktQNCaAACEEgCAUALwAM9/gEkEACCUANzL7T8wjAAAhBIAgFACcBfPf4B5BICd/F9g0J0AAIQSAIBQAvAxLwCAkQQAIJQAAIQSgA94/gNMJQAAoQQAIJQAAIQSgPd4AQAMJgAAoT6t/gIATvT31xvn+D8++05W2yYAwFQ3p//HvyQDHgG9yQsA6Oud9X/o75lNAIBp7l/28AYIADDKo5ue3AABAObYt+axDRCA27wAAMYTAGCIZ27kMw8BAgAQSgAAQgkAQCgBuMEbYCCBAACEEgB2ck6C7gQAGOKZb+6W+Y3hBAAglAAAc+y7kc+8/d8EABjm0TWPXf9NAH7m3SZ0d/+mJ6//JgDASPcse/j6b/5ISGCql333ZwK/QwCAyWz9OzwCYj/vS6A1AQAIJQAAoQQAIJQAAIQSgFe81QRyCABPkUzoSwAAQgkAQCgBAAglAAChBIBneQ8MTQkAQCgBAAglAAChBAAglABwAO+BoSMBAAglAAChBIBjeAoE7QgAQCgBAAglAAChBIDDeA0AvQgAQCgBAAglABzJUyBoRAAAQgkAQCgB4GCeAkEXAgAQSgAAQgnAK1/++rz6S5jAUyBoQQAAQgkAQCgB4BSeAkF9AgAQSgA4i0MAFCcAAKEEgBM5BEBlAgAQSgD+y/8LBoQQAM7lKRCUJQAAoQSA0zkEQE0CABBKALiCQwAUJAAAoQTgBr8T9AwOAVCNAACEEgCu4xAApQgAQCgB4FIOAVCHANzmPTAwngBwNYcAKEIAAEIJAAs4BEAFAvAmrwFOpQGwnAAAhBIAlnEIgLUEACCUALzHa4CzOQTAQgLAYhoAqwgAQCgBYD2HAFhCAD7gNcA1NACuJwAAoQSAKhwC4GIC8DFPgS6jAXAlAaAWDYDLCABAKAGgHIcAuIYA3MVrgItpAFxAAChKA+BsAgAQSgDu5SnQ9RwC4FQCQGkaAOcRgAc4BCyhAXASAaABDYAzCABAKAF4jKdAqzgEwOEEgDY0AI4lAA9zCFhIA+BAAkAzGgBHEQD60QA4hADs4SnQchoAzxMAutIAeJIA7OQQUIEGwDMEgN40AHYTgP0cAorQANhHAJhAA2AHAWAIDYBHCcBTPAUqRQPgIQLAKBoA9xOAZzkEVKMBcCcBYCANgHsIwAEcAgrSAPiQADDWlz+/ygC8QwCO4RBQlgbAWwTgMBpQlgbATQJABA2An/3y62+/r/4aRjE0xTmowXdOAGRRaPhOAA7mBrM+DYAXAkAiv0MUNgE4g0NAFxpAOAE4hQZ0oQEkEwDSeRxELAE4i0NALxpAIAGAbxwFSCMAJ3II6EgDyOH/BD6dQWlKvxnPCQBu80SI8QTgdG4kW9MABvMI6CJ2pDshZx4nALiLJ0LM4wRwHfMxhtMAMwjApTRgEhmgOwG4mgYMIwP05R0APMW7AfpyAljAXkzlNEAvArCGBsymBLQgAMtowHgyQHHeAcBZvB6gOCeAlaxDFAcCqhGAxTQgkBJQhACspwGxlIC1BKAEDQinBN99+fOrfxuX+bT6CwBe3QEEzp8boFWcAKrwGeA/xpfg5jU//lddigAUogG8Y8AyfniFD/g19iIAtWgAd2qxlQ9dzy1+RcMIQDkawD7LB/SZS3f5F59JACrSAI514LyecXFa/1UEoCgNIIT1X8j3AirKp4IErvO1BKAunw1mc4UvJwCl+YQwlWu7AgGozueEeVzVRQhAAz4tTOJ6rkMAevCZYQZXcikC0IZPDt25hqsRgE58fujL1VuQADTjU0RHrtuaBKAfnyV6ccWWJQAt+UTRhWu1MgHoyueK+lylxQlAYz5dVOb6rE8AevMZoyZXZgu+HfQQvn00RZj+RpwAhvCpowLXYS8CMIfPHmu5AtsRgFF8AlnFtdeRdwAzeSXAZUx/X04AM/lMcg1XWmsCMJZPJmdzjXXnEdB8HgdxONM/gxPAfD6rHMsVNYYARPCJ5SiupUk8AsricRC7mf55nACy+AyzjytnJCeAUI4C3Mn0D+YEEMqnmnu4TmZzAkjnKMBNpj+BALBtMsAPTH8Oj4DYNp95/uFKiOIEwCuOArFMfyAB4AYZiGL6YwkAb5KB8Ux/OO8AeJN1mM1/X5wA+JijwDCmnxcCwL1kYADTz48EgMfIQFOmn58JADspQQt2n3cIAE+RgbJMPx8SAA4gA6WYfu4kABxJCRay+zxKADieDFzM9LOPAHAiJTiV3edJAsDpZOBwpp9DCADXUYIn2X2OJQCsIQZ3MvqcRwBYTAlusvtcQAAoJDwGRp+LCQBFhcTA6LOQANDAsBgYfYoQAPpp1wOLT00CwBBFqmDraUQAmO/wNlh5ZhAAgFD+UHiAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAEAoAQAIJQAAoQQAIJQAAIQSAIBQAgAQSgAAQgkAQCgBAAglAAChBAAglAAAhBIAgFACABBKAABCCQBAKAEACCUAAKEEACCUAACEEgCAUAIAEEoAAEIJAECo/wMV1RG1vmP4dwAAAABJRU5ErkJggg==";
const ICON_180_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAALQAAAC0CAIAAACyr5FlAAAEaElEQVR4nO3dS3ITSxhE4TLBzBFegKd4fV6D18D6xF4YFNHIkrLVj3rkX3W+IdfEtZpDlltY8svr23sCHvnR+xOAL+KARByQiAMScUAiDkjEAYk4IBEHJOKARByQiAMScUAiDkjEAYk4IBEHJOKARByQiAMScUAiDkjEAeln70+gp6/Py+2v/P7o8pl4miiO+xRuP4Ayvhs8jqdB/P9IyrgzZhzbm0hkoY0Wx64sEmWsGiSOvU38+12UsSp8HMeySJSxQeA4DmeRKGObqE+CUUYD8ZbjTBaJMvYIthyU0VKY5TiZRaKM/WIsx/kycECAOIqUwWwcYH2slBoMyjjGdzkoozvT5Zjni4w/l2+P9NeHUcovhm9SW7AM59m4yeKaSSJ2xwplPP2vzXjFMc9pEoJRHGXLiDsb2z+mNpc42AxDLnGU5TwbgVjEwWx46h9H8TL8Z2PLnarD3WznONgMZ/2XY07rw+AwG6nvM6Q1ZsP/TLnh/PR5t39b4UDJrGq4wbECqU8clWYj3JlirkMcHChRcKxAah1HvdngTCmO5YDUNA6+2oiF5YBEHJDaxcGZEs4gy8GtSg2N4mA2IhpkOVADcUBqEQdnSlAsByTigGT6Knusu/7mwnrfS1Z9OfiCo7ibbzut98JJjpVgHqZQqQ/igEQckIgDEnEE8/DepNINS904mt2qTHVPdJNCvVtZnucIqc3r5DhWIBEHJOKARByQxoljqhuWNsaJA8URB6Sh4uBkKWuoOFAWcUAaLQ5OloJGiwMFEQekyv9k3+P1zZwspbAckMaMg/EoYsw4UMSwcTAe5w0bB86r/3LIfm/IxHicNPhy0McZg8eBM8aPg/E4rMnbPvV+H0j6OGb85cjo44BZ4sABrd6ktvfJkhiP/eZaDvrYpeEb4xuMR6KPPeZajow+NpoxjkQf27T9MV4eJ0tGH09NuhwZfaxr/qNDncYj0ceqqZcj+/q8kMhDPX5cudl4ZPRxr89y0EcIHCvfcMRc6xaH53hk9JG9vL69d/zfm/8xOBfcAMfKmslPmc7LkezHYzHhivSPI8XpI5unEos4UrQ+stqVfH1e+obIG+MftwRd9o/Q5++Jy3Ikp4ty3vZcVh519/PLKI40Vh8ndS8jud3KOlwRBybXwSuOZHNdOvK5AnZxJKer057VY3eMI5ldo2bcHrVpHMnvStVm+Hi97lYeGv4WxjCLzHc5FrbXrgjnRxcgjuR9Bc8wf1wBjpVrwxwx5llkMZZjEeKaPhXlUQRbjkXQCYmSRRZsORaxrnIW7nOOuhyLEBMSLossfByZbSJBs8gGiWNhUknoJhajxZF1TGSMLLIx41g0q2SkJhaDx3GteChDBnFtojju7cpl+BTuTR0H1kV9EgwNEAck4oBEHJCIAxJxQCIOSMQBiTggEQck4oBEHJCIAxJxQCIOSMQBiTggEQck4oBEHJCIAxJxQCIOSMQBiTggEQck4oBEHJCIAxJxQCIOSMQBiTggEQekvx1rGGLFt4wqAAAAAElFTkSuQmCC";

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Persisted {
    bundles: HashMap<String, Value>,
    prekeys: HashMap<String, Vec<Value>>,
    envelopes: HashMap<String, Vec<Value>>,
}

fn state_file() -> String {
    std::env::var("NOCTURNE_STATE_FILE").unwrap_or_else(|_| "nocturne-relay-state.json".into())
}

fn persist(inner: &Inner) {
    let data = Persisted {
        bundles: inner.bundles.clone(),
        prekeys: inner.prekeys.clone(),
        envelopes: inner.envelopes.clone(),
    };
    if let Ok(json) = serde_json::to_string(&data) {
        let _ = std::fs::write(state_file(), json);
    }
}

#[derive(Default)]
struct Inner {
    bundles: HashMap<String, Value>,
    prekeys: HashMap<String, Vec<Value>>,
    envelopes: HashMap<String, Vec<Value>>,
    /// recipient_id -> live delivery channel
    live: HashMap<String, broadcast::Sender<String>>,
}

type Shared = Arc<Mutex<Inner>>;

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);
    let app = Router::new()
        .route("/", get(|| async { Html(APP_HTML) }))
        .route("/index.html", get(|| async { Html(APP_HTML) }))
        .route(
            "/manifest.webmanifest",
            get(|| async { ([(header::CONTENT_TYPE, "application/manifest+json")], MANIFEST) }),
        )
        .route(
            "/sw.js",
            get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], SERVICE_WORKER) }),
        )
        .route("/icon-192.png", get(|| async { ([(header::CONTENT_TYPE, "image/png")], decode_b64(ICON_192_B64)) }))
        .route("/icon-512.png", get(|| async { ([(header::CONTENT_TYPE, "image/png")], decode_b64(ICON_512_B64)) }))
        .route("/icon-180.png", get(|| async { ([(header::CONTENT_TYPE, "image/png")], decode_b64(ICON_180_B64)) }))
        .route(
            "/icon.svg",
            get(|| async { ([(header::CONTENT_TYPE, "image/svg+xml")], ICON) }),
        )
        .route("/health", get(health))
        .route("/v1/bundles", post(post_bundle))
        .route("/v1/bundles/{identity_id}", get(get_bundle))
        .route("/v1/prekeys", post(post_prekeys))
        .route("/v1/prekeys/{identity_id}", get(get_prekey))
        .route("/v1/envelopes", post(post_envelope))
        .route("/v1/envelopes/{recipient_id}", get(collect_envelopes))
        .route("/v1/ws/{recipient_id}", get(ws_handler))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(cors)
        .with_state({
            let shared = Shared::default();
            if let Ok(raw) = std::fs::read_to_string(state_file()) {
                if let Ok(saved) = serde_json::from_str::<Persisted>(&raw) {
                    let mut inner = shared.lock().unwrap();
                    inner.bundles = saved.bundles;
                    inner.prekeys = saved.prekeys;
                    inner.envelopes = saved.envelopes;
                    println!("restored relay state from {}", state_file());
                }
            }
            shared
        });
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind relay port");
    println!("nocturne-relay (axum) listening on http://0.0.0.0:{port}");
    println!("stores: public bundles, one-time prekeys, ciphertext only");
    axum::serve(listener, app).await.expect("serve relay");
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "nocturne-relay",
        "framework": "axum",
        "accounts": "none — no phone, no email, no registration",
        "stores": "public bundles, one-time prekeys, ciphertext envelopes only",
        "live": "websocket /v1/ws/:recipient_id"
    }))
}

async fn post_bundle(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let Some(id) = body.get("identity_id").and_then(Value::as_str).map(str::to_owned) else {
        return error("bundle needs identity_id");
    };
    { let mut inner = state.lock().unwrap(); inner.bundles.insert(id.clone(), body); persist(&inner); }
    Json(json!({ "stored_bundle_for": id })).into_response()
}

async fn get_bundle(State(state): State<Shared>, Path(id): Path<String>) -> Response {
    match state.lock().unwrap().bundles.get(&id) {
        Some(bundle) => Json(bundle.clone()).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no bundle" }))).into_response(),
    }
}

async fn post_prekeys(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let (Some(id), Some(keys)) = (
        body.get("identity_id").and_then(Value::as_str).map(str::to_owned),
        body.get("prekeys").and_then(Value::as_array).cloned(),
    ) else {
        return error("needs identity_id and prekeys[]");
    };
    let mut inner = state.lock().unwrap();
    let stack = inner.prekeys.entry(id.clone()).or_default();
    stack.extend(keys);
    let count = stack.len(); persist(&inner);
    Json(json!({ "prekeys_waiting_for": id, "count": count })).into_response()
}

async fn get_prekey(State(state): State<Shared>, Path(id): Path<String>) -> Response {
    let mut inner = state.lock().unwrap();
    match inner.prekeys.get_mut(&id).and_then(Vec::pop) {
        Some(key) => Json(json!({ "identity_id": id, "prekey": key })).into_response(),
        None => (StatusCode::NOT_FOUND, Json(json!({ "error": "no prekeys left" }))).into_response(),
    }
}

async fn post_envelope(State(state): State<Shared>, Json(body): Json<Value>) -> Response {
    let Some(recipient) = body.get("recipient_id").and_then(Value::as_str).map(str::to_owned)
    else {
        return error("envelope needs recipient_id");
    };
    let mut inner = state.lock().unwrap();
    // Live delivery first: if the recipient is connected, push now and
    // don't queue. Otherwise queue for their next poll/connect.
    if let Some(tx) = inner.live.get(&recipient) {
        if tx.receiver_count() > 0 && tx.send(body.to_string()).is_ok() {
            return Json(json!({ "delivered_live_to": recipient })).into_response();
        }
    }
    let queue = inner.envelopes.entry(recipient.clone()).or_default();
    if queue.len() >= 500 {
        return error("recipient queue full");
    }
    queue.push(body);
    let waiting = queue.len();
    persist(&inner);
    Json(json!({ "queued_for": recipient, "waiting": waiting })).into_response()
}

async fn collect_envelopes(State(state): State<Shared>, Path(id): Path<String>) -> Json<Value> {
    let envelopes = {
        let mut inner = state.lock().unwrap();
        let taken = inner.envelopes.remove(&id).unwrap_or_default();
        persist(&inner);
        taken
    };
    Json(json!({ "recipient_id": id, "envelopes": envelopes }))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Shared>,
    Path(recipient): Path<String>,
) -> Response {
    ws.on_upgrade(move |socket| ws_session(socket, state, recipient))
}

async fn ws_session(socket: WebSocket, state: Shared, recipient: String) {
    let (mut sender, mut receiver) = socket.split();
    let (queued, mut rx) = {
        let mut inner = state.lock().unwrap();
        let queued = inner.envelopes.remove(&recipient).unwrap_or_default();
        let tx = inner
            .live
            .entry(recipient.clone())
            .or_insert_with(|| broadcast::channel(64).0);
        (queued, tx.subscribe())
    };
    for envelope in queued {
        if sender.send(Message::Text(envelope.to_string().into())).await.is_err() {
            return;
        }
    }
    loop {
        tokio::select! {
            pushed = rx.recv() => match pushed {
                Ok(text) => {
                    if sender.send(Message::Text(text.into())).await.is_err() { break; }
                }
                Err(_) => break,
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Ping(payload))) => {
                    if sender.send(Message::Pong(payload)).await.is_err() { break; }
                }
                Some(Ok(_)) => {}
                _ => break,
            },
        }
    }
}

fn error(message: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": message }))).into_response()
}

/// Minimal base64 decoder for the embedded PNG icons (the repo push
/// path is text-only, so icons travel as base64 in source).
fn decode_b64(input: &str) -> Vec<u8> {
    fn val(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c) << (18 - 6 * i);
        }
        let take = chunk.len() - 1;
        for i in 0..take {
            out.push((n >> (16 - 8 * i)) as u8);
        }
    }
    out
}
