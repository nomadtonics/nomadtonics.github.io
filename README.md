# Nocturne

Privacy-first, post-quantum messaging. Pure Rust. No phone, no email,
no accounts — a 24-word recovery phrase is the only login.

**Live:** https://nocturne-hv4p.onrender.com/ (build v54)

## Stack (right tool per layer)

- `common` — shared protocol types and relay request signing.
- `coreclient` — identity, signed public bundles, one-time prekeys,
  hybrid **X25519 + ML-KEM-768** sealed-sender envelopes with an
  Ed25519 signature inside the payload, safety numbers, seen-based
  disappearing-message expiry, MLS-style epoch prototype. 15 tests.
- `applogic` — client state, incoming handling, media sanitising,
  push tokens, encrypted history backup/restore.
- `backend` + `server` — **Axum** ciphertext-only relay: bundles,
  prekeys, envelope queue, WebSocket live delivery, short invite
  codes, Giphy proxy, Web Push. Signed relay writes; envelope send
  stays unsigned to preserve sealed sender. Serves the app.
  Relay state persists in Postgres when `DATABASE_URL` is set
  (single-row `nocturne_relay_state` table) and survives spin-down
  and redeploys; without it, a local JSON file is used for
  development. Check `/health` for `persistence`,
  `database_write_ok` and `state_counts`. 12 tests.
- `app` — **Leptos** reactive UI compiled to WebAssembly, embedded
  into the relay (`scripts/embed-ui.py`). Signal-style screens,
  no bottom menu (profile avatar opens Settings), gold Nocturne
  header, chats latest-first.
- `test_harness` — demo/identity CLI.

## Features

One-time invite codes + QR, 1:1 and group chats (member picker),
Note to self, reactions, reply/forward/copy/info, message edit,
view-once photo/GIF, swipe pin/mute/archive, disappearing messages
(clock starts when first seen), in-chat search, typing indicators
(no online/last-seen), voice messages, photos, Giphy GIFs/stickers
with create/recents/favourites, per-chat wallpapers, profile photo
with Signal-style crop, safety-number verification, push
notifications with sender names resolved on-device only, light/dark
theme.

## Build

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && trunk build --release && cd ..
python3 scripts/embed-ui.py
cargo build --release -p nocturne-relay
```

## Honest limits

Prototype, unaudited — not for real secrets yet. Classical Ed25519
signatures (ML-DSA roadmap), no real MLS/OpenMLS yet (see
`docs/AIR-MLS-STUDY.md`), identity secrets in browser localStorage
pending a WebCrypto device-key refactor, iOS keyboard accessory
pill cannot be hidden by a web/PWA app (native iOS plan in
`docs/IOS-TESTFLIGHT-PLAN.md`). Render free Postgres expires
27 Jan 2027 — migration prepared in `docs/DB-MIGRATION.md`, not run.

See `docs/ENCRYPTION.md` for the encryption design and
`docs/GIFS.md` for the GIF/sticker proxy.
