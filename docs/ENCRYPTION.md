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

## v2 hardening (29 Dec 2026)

Audit found the sealed-sender payload was *unauthenticated*: anyone
holding a public one-time prekey could forge a message claiming any
sender. Fixed in envelope v2, backward-compatible both ways (old
clients ignore the new fields; new clients accept legacy v1 as
unauthenticated during the upgrade window, and reject unsigned v2):

- **Sender authentication** — Ed25519 signature inside the payload
  over sender/recipient/prekey/ephemeral/KEM-ciphertext/nonce and a
  hash of the text. Forgery and transplant tests in `nocturne-core`.
- **Padding** — plaintext padded to size buckets (512B–256KB), so
  ciphertext length reveals only the bucket.
- **Contributory DH check** — low-order X25519 points rejected.
- **History backup v2** — HKDF domain-separated key + AAD; legacy
  v1 backups still decrypt.
- **Safety numbers** — Signal-style 12×5-digit number from both
  identity IDs, shown in chat options with a verified mark.

Still honest limits: identity/prekey secrets are stored unencrypted
in browser localStorage (next: WebCrypto non-extractable device key
in IndexedDB — needs an async storage refactor, not rushed);
Ed25519 bundle signatures are not post-quantum (ML-DSA when the
crate ecosystem matures); per-message forward secrecy already comes
from one-time prekeys consumed on receipt, but there is no
post-compromise healing within a conversation yet — that is the
real-MLS (OpenMLS) migration, deferred deliberately rather than
ripped-and-replaced. Unaudited; not for real secrets.

## Relay hardening (31 Dec 2026, build v42)

- **VAPID key in configuration** — the push private key is loaded
  from the `VAPID_PRIVATE_KEY_PEM` server environment secret, never
  from source. The previously committed key was rotated/revoked.
  Clients fetch the current public key from
  `GET /v1/push/public-key` and re-subscribe if it changed.
- **Signed relay requests** — writes to an identity's own resources
  (bundle, prekeys, invites, history, push subscription) and reads
  that drain its queue/history (envelope collect, WebSocket,
  history restore) require an Ed25519 signature from that identity
  over method + path + timestamp + body hash (5-minute window).
  Prekeys must additionally carry the owner's prekey signature.
- **Envelope submission stays unauthenticated on purpose** —
  signing it would reveal the sender to the relay and break sealed
  sender. It is instead recipient-checked, shape/size validated
  and rate limited; the sender is authenticated inside the
  ciphertext (envelope v2). Prekey fetch is likewise public
  (authenticating the fetcher would reveal who is about to message
  whom) and bounded by per-IP/per-target rate limits; residual
  prekey-drain risk is mitigated by clients re-uploading on open.
- **Validation + rate limiting** — identity-ID format, bundle
  signature/fingerprint, payload types/sizes (bundle, history,
  push endpoint/keys, envelope fields) and fixed-window per-IP /
  per-target limits on writes, reads, envelopes and prekey pops.
