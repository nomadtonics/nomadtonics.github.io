# Nocturne encryption: one system for 1-to-1 and 1-to-many

## Where we differ from Signal

Signal runs **two** systems: Double Ratchet (+ PQXDH) for 1-to-1,
Sender Keys for groups. Two systems = two code paths, two security
stories, and groups get weaker guarantees (no post-compromise
security per message, sender-key distribution over pairwise chats).

Nocturne uses **one** system, following MLS (RFC 9420): every
conversation is an *epoch group*. A 1-to-1 chat is a group of two.
Same code, same guarantees, any size.

## The design

1. **Identity** — keys generated on-device, no phone/email. ID is a
   fingerprint of the public keys. (Already built.)
2. **First contact** — one-time prekeys; the welcome (epoch secret)
   is delivered inside a **hybrid X25519 + ML-KEM-768** envelope, so
   an attacker must break classical *and* post-quantum halves.
   (Already built in `nocturne-core`.)
3. **Epochs** — membership changes rotate the epoch secret with
   fresh randomness. Removed members cannot read the future; new
   members cannot read the past; rotation also heals after a
   suspected compromise. (Prototype in `epoch.rs`, tested.)
4. **Per-sender hash chains** — each message key is derived from a
   one-way chain, giving forward secrecy inside an epoch.
5. **Metadata resistance** — sealed sender (identity inside the
   ciphertext), padded message sizes (buckets), and a mailbox token
   that rotates every epoch so the relay cannot link a conversation
   across time. The relay sees ciphertext, size bucket, timing.
6. **Signatures** — Ed25519 today; ML-DSA (post-quantum signatures)
   is the upgrade path so bundle forgery also resists quantum attack.

## Honest limits / production path

- `epoch.rs` is a simplified model. Production should adopt real
  MLS TreeKEM (e.g. OpenMLS) for O(log n) updates and per-commit
  post-compromise security, with a PQ ciphersuite as standards land.
- No cover traffic yet: timing analysis by a global observer is out
  of scope for the prototype (mixnet-style delays are a research
  direction, with real latency costs).
- Unaudited. Do not use for real secrets yet.

## Pure-Rust client

`crates/nocturne-ui` is a Leptos (reactive signals) UI compiled to
WebAssembly — no JavaScript application code. It links
`nocturne-core` directly, so ML-KEM-768 PQE runs on-device in the
browser, in the Tauri desktop shell, and in the Tauri mobile shell
from one codebase. Layout is responsive: two-pane on desktop,
single-pane with full-screen chat on phones, safe-area aware.
Build: `trunk build --release` in `crates/nocturne-ui`, output to
`app/`, which the Tauri shell and the Axum relay serve.
