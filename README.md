# Nocturne 🌙

Privacy-first, post-quantum messaging. Pure Rust. No phone, no email, no accounts.

**Live:** https://nocturne-hv4p.onrender.com/

## Stack (right tool per layer)
- `crates/nocturne-core` — identity, signed public bundles, one-time prekeys,
  hybrid **X25519 + ML-KEM-768 (PQE)** sealed-sender envelopes, MLS-style epoch
  encryption (one system for 1:1 and 1:many). 7 tests.
- `crates/nocturne-relay` — **Axum** ciphertext-only relay: bundles, prekeys,
  envelope queue, WebSocket live delivery, short invite codes. Serves the app.
  Relay state (bundles, prekeys, queued envelopes, invites, encrypted history
  backup, push subscriptions) persists in Postgres when `DATABASE_URL` is set
  (single-row `nocturne_relay_state` table), so it survives host spin-down and
  redeploys; without it, a local JSON file is used for development. Check
  `/health` for `persistence` and `database_write_ok`.
- `crates/nocturne-ui` — **Leptos** reactive UI compiled to WebAssembly.
  Responsive: full-screen mobile flow, desktop split (app in left column,
  chat on the right), OS-style bottom bar (iOS/Android/desktop).
- `crates/nocturne-cli` — demo/identity CLI.
- `src-tauri/` — desktop/mobile shell scaffold (installers via CI).

## Features
Short invite codes (`nocturne-XXXX-XXXX`), profile + avatar, recovery key
(log back into the same account anywhere), 1:1 + group chats, note to self,
chat search, timestamps, unread badges, chat options (fingerprint verify,
clear, block, delete), notifications, light/dark theme, settings/about/help.

## Honest limits
Prototype, unaudited — not for real secrets yet. Classical Ed25519 signatures
(ML-DSA roadmap), relay state needs `DATABASE_URL` set to survive free-hosting spin-down (free Postgres tiers may expire — e.g. Render's free database expires after 30 days), identity lives
on-device (recovery key is the way back in).

See `docs/ENCRYPTION.md` for the encryption design.
