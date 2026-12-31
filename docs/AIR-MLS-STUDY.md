# Air (phnx-im/air) MLS study — what Nocturne can adopt

Studied 31 Dec 2026, shallow clone at commit `acf74f0e` (23 Dec 2026).
Air is AGPL-3.0-or-later: **study only — no code copied into Nocturne.**
This doc describes architecture and ideas, in our own words.

## How Air does MLS

### Library: OpenMLS from git, with draft features
- `openmls`, `openmls_rust_crypto`, `openmls_traits`,
  `openmls_basic_credential` are pinned to a **git revision** of
  openmls/openmls (not crates.io), with features
  `draft-ietf-mls-pq-ciphersuites`, `virtual-clients-draft`,
  `unchecked-conversions`, `0-8-1-storage-format`.
- Storage: `openmls_sqlite_storage =0.3.0` on client; `sqlx`
  (SQLite client-side, Postgres server-side).
- Lesson: production PQ-MLS today means tracking a moving draft
  implementation, pinned by rev, with storage-format migration pain
  (their Cargo.toml comments document exactly that).

### APQMLS: two MLS groups combined (the big idea)
Their `apqmls` crate implements draft-ietf-mls-combiner: every
conversation is **two parallel MLS groups** — one traditional
ciphersuite, one post-quantum — bound together by an `ApqInfo`
group extension. Membership changes commit to both; application
secrets combine both, so an attacker must break classical *and* PQ.
Modes: confidentiality-only (PQ KEM + classical signatures) or
confidentiality+authentication (PQ KEM + ML-DSA signatures).
- Ciphersuites in production config (`common/src/mls_group_config.rs`):
  traditional `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` +
  PQ `MLS_128_MLKEM768_AES256GCM_SHA384_Ed25519`.
- Library defaults are stronger (ML-KEM-1024 + P384, or ML-KEM-1024 +
  ML-DSA-87) but the app config currently uses ML-KEM-768 + Ed25519.
- Traditional group can be used alone for cheaper non-PQ updates;
  membership updates always touch both.
- Validation is extensive: ciphersuite pairing rules, mode implied by
  signature algorithm, mismatch rejection — with dedicated tests.

### Group configuration choices worth copying (ideas, not code)
- `MAX_PAST_EPOCHS = 5` retained message secrets.
- Sender ratchet: out-of-order tolerance 20, max forward distance 1000.
- Required capabilities/extensions declared up front (custom
  extensions, LastResort key packages, AppDataDictionary, SelfRemove,
  custom proposals) — versioning discipline from day one.
- Pure-plaintext wire format policy for proposals/commits (metadata
  trade-off made explicitly).

### Server split: AS / QS / DS
Backend is three services (one Rust workspace, gRPC between them,
axum + Postgres + S3 attachments):
- **AS (auth service)** — registration, usernames, credentials,
  privacy-pass tokens, invitation codes. No phone/email.
- **QS (queueing service)** — per-client queues and **key packages**;
  key packages are stored *sealed* (encrypted at rest under a draft
  ML-KEM-1024-P384 KEM — hpke-rs pinned because changing it would make
  stored packages unreadable).
- **DS (delivery service)** — group operations: create group, commits,
  welcome info, epoch snapshots, resync, ghost leaves, upload quotas.
  The DS orders group operations — MLS needs a consistent commit order,
  and Air makes the server do it rather than peer gossip.
- Metadata resistance: pseudonyms, bucket keys, padding (padme),
  proof-of-work, rate limiting.

### Identity & credentials
- Custom credential hierarchy (AS credential → intermediate → user
  credential, CSR-style), carried inside MLS BasicCredential payloads.
- **Self-group**: each user has an MLS group of their own devices;
  device linking, profile and username sync ride on it.
- **Virtual clients** (draft): a user's devices act as one virtual
  leaf in conversation groups via an emulation/self group, with
  derivation-epoch retention (24h / max 50) so sibling devices can
  process each other's operations. This is how multi-device works
  without every device being a leaf everywhere.
- Key packages: batches, last-resort packages, friendship/connection
  packages for first contact, staged packages on the QS.

### Client shape
`coreclient` (all logic, SQLite, outbound queues with retry/resync,
receipts/reactions queues) → `applogic` (flutter_rust_bridge) →
Flutter app. Native apps, not web. Heavy investment in offline
queues, resync, and recovery — the unglamorous half of MLS.

## Nocturne today, honestly compared

| | Air | Nocturne |
|---|---|---|
| Group crypto | Real MLS TreeKEM (OpenMLS), epochs, FS+PCS per commit | `epoch.rs` prototype: shared epoch secret + per-sender hash chains (292 lines, not wired into live path) |
| PQ | APQMLS combiner: X25519 group + ML-KEM-768 group | Hybrid X25519+ML-KEM-768 envelope per message (one-time prekeys) |
| 1-to-1 | MLS group of 2 (virtual clients) | Pairwise envelopes; groups fan out pairwise |
| Identity | AS-issued credential hierarchy, usernames | Self-generated keys, fingerprint ID, safety numbers |
| Key packages | QS-stored, sealed, last-resort, batches | One-time prekeys on relay, signed, capped |
| Server | AS/QS/DS, Postgres, orders commits | Single Axum relay, ciphertext-only, Postgres snapshot |
| Multi-device | Virtual clients + self-group | Recovery-phrase re-login + history backup |
| Client | Flutter + Rust core, SQLite | Leptos/WASM PWA, localStorage |
| Audit | Protocol implementation audited (per README) | Unaudited prototype |

Nocturne's envelope design already gets hybrid PQ confidentiality and
per-message FS for 1-to-1. What it lacks vs MLS: post-compromise
healing inside a conversation, O(log n) group updates, one system for
1-to-1 and groups, and multi-device as first-class leaves.

## What Nocturne can adopt, in order

1. **OpenMLS for groups first** (not APQMLS yet): one MLS group per
   group chat, traditional ciphersuite
   `MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519` — matches our
   Ed25519 identity. Keep pairwise hybrid envelopes for 1-to-1 during
   transition; MLS welcome delivered inside existing envelope.
2. **Key packages replace group prekeys**: publish signed key packages
   to the relay (our signed-write relay already fits the QS role);
   last-resort package so invites never fail dry.
3. **Relay as DS-lite**: relay orders commits per group (sequence
   number per group epoch) and stores welcome/commit ciphertext.
   Our relay already stores ciphertext only — extend, don't rebuild.
4. **Group config discipline**: max past epochs, sender-ratchet
   tolerances, required capabilities — copy the *values/ideas* above.
5. **APQMLS later**: once single-group MLS is stable, add the PQ
   companion group (ML-KEM-768 ciphersuite) with our own combiner
   logic written from the IETF draft — not Air's AGPL code.
6. **Self-group for multi-device** when native app lands; virtual
   clients are draft-stage even for Air — defer.
7. **Storage**: OpenMLS needs a storage provider. In WASM that means
   implementing `StorageProvider` over IndexedDB (async problem — the
   same refactor our localStorage-secrets fix needs). Native SwiftUI
   app would use SQLite storage like Air.

## Migration steps (proposed)

1. Spike: OpenMLS in `nocturne-core` behind a feature flag; two-client
   group create/add/message in tests. Check WASM build size + whether
   `openmls_rust_crypto` compiles to wasm32. *(Days)*
2. Storage provider over existing localStorage first (sync, simple),
   IndexedDB later. *(Days)*
3. Relay: key-package publish/fetch + per-group commit ordering
   endpoints, signed writes reusing v42 auth. *(~1 week)*
4. UI: group chats switch to MLS path; 1-to-1 stays envelope;
   fallback flag. Two-phone test incl. add/remove member, offline
   catch-up, epoch healing after simulated compromise. *(1–2 weeks)*
5. APQ combiner from draft; PQ group alongside. *(Weeks, after 4 stable)*
6. Audit readiness: threat model doc, test vectors, external review
   before claiming production security.

## Effort & risks

- **Draft churn**: PQ ciphersuites + virtual clients are IETF drafts;
  Air pins git revs and eats storage migrations. We would too.
- **WASM**: OpenMLS on wasm32 + storage async is the biggest unknown;
  spike first, kill criteria defined up front.
- **Metadata**: MLS commits/welcomes reveal group structure to the
  relay (who/when/epoch) more than sealed-sender envelopes do.
  Air accepts DS visibility; Nocturne's sealed-sender story would
  weaken for groups unless we add padding/pseudonym layers.
- **Licence**: AGPL — ideas and draft specs only; any copied code
  would force Nocturne open under AGPL. OpenMLS itself is MIT.
- **Complexity budget**: Air is ~a team-years codebase (1,770 commits,
  AS/QS/DS, Flutter). Adopt the protocol, not the whole architecture:
  our single relay + PWA stays, MLS slots into core + relay endpoints.
- **Don't rip-and-replace**: envelope 1-to-1 works and is hardened
  (v42). MLS groups alongside, migrate when proven on Popeye's phones.

## Bottom line

Air validates Nocturne's direction (Rust, MLS, no phone/email, PQ)
and shows the production shape: OpenMLS + combiner for PQ, server
orders commits, key packages on a queueing service, self-group for
devices. The adoptable core for us is steps 1–4 above; APQMLS and
virtual clients are phase two. Biggest risk is WASM storage, not crypto.
