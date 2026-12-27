# Nocturne — quantum-resistant messaging without phone or email

A Signal-like messenger prototype written in Rust.

- **No phone number. No email. No registration.** Your identity is a set of
  keys generated on your device. Your ID is a fingerprint of your public
  keys, shared as a QR code or invite link.
- **Quantum-resistant encryption.** Every message key is derived from both
  X25519 (classical) and ML-KEM-768 (post-quantum, NIST FIPS 203), mixed
  with HKDF-SHA256 — the same hybrid idea Signal uses in PQXDH. An attacker
  must break *both* halves to read a message, including an attacker who
  records traffic today and decrypts it with a future quantum computer
  ("harvest now, decrypt later").
- **A relay that knows almost nothing.** The server stores public bundles,
  one-time prekeys, and ciphertext envelopes. The sender's identity travels
  inside the encrypted payload (sealed-sender style), so the relay sees only
  recipient ID, size, and timing.

> ⚠️ **Prototype — not audited, not for real secrets yet.** The cryptography
> uses established algorithms and libraries, but the protocol around them
> (this code) has had no independent review. See "Roadmap" for what
> production requires.

## Quick start

You need Rust (https://rustup.rs), then:

```bash
# Two identities, one encrypted message, relay's-eye view included:
cargo run -p nocturne-cli -- demo "hello from Nocturne"

# Create an identity and print its public bundle:
cargo run -p nocturne-cli -- identity "Popeye"

# Run the relay (127.0.0.1:8787):
cargo run -p nocturne-relay

# Tests, including tamper and prekey-swap attacks:
cargo test
```

## How it works

```
Alice's device                     Relay                     Bob's device
--------------                     -----                     ------------
                                   stores Bob's public
                                   bundle + one-time
                                   prekeys (public only)
fetch Bob's bundle + 1 prekey ───►
verify Bob's signature
  (relay can't swap keys)
ephemeral X25519  ─┐
ML-KEM-768 encaps ─┴─► HKDF ─► message key
ChaCha20-Poly1305 encrypt
  [sender bundle + text]
send envelope ───────────────────► queue ciphertext ───────► fetch envelope
                                   (cannot read it)          X25519 + ML-KEM
                                                             decapsulate,
                                                             same HKDF key,
                                                             decrypt, verify
                                                             Alice's signature,
                                                             delete prekey
```

### Identity without registration

`Identity::generate()` creates three key pairs locally:

| Key | Algorithm | Job |
| --- | --- | --- |
| Signing | Ed25519 | Proves bundles/prekeys/messages are really yours |
| Classical | X25519 | Diffie–Hellman half of the message key |
| Post-quantum | ML-KEM-768 | Quantum-resistant half of the message key |

Your ID, e.g. `nocturne-9f2c-…`, is `SHA-256` over your public keys. Nobody
issues it and nobody can revoke or reset it — which also means **losing
your device keys means losing the identity**, unless a backup/recovery
design is added (roadmap).

### One-time prekeys

So Alice can message Bob while he's offline, Bob pre-publishes signed
one-time prekeys. Each is handed out once by the relay and the secret half
is consumed on decrypt (enforced by Rust's ownership: `decrypt_with_prekey`
takes the secret by value). Deleting prekey secrets after use is what gives
past messages forward secrecy in this v1 design.

### Relay API

| Route | Meaning |
| --- | --- |
| `GET /health` | Status; states what the relay stores |
| `POST /v1/bundles` | Publish a public identity bundle |
| `GET /v1/bundles/:identity_id` | Fetch a bundle |
| `POST /v1/prekeys` | Publish a one-time prekey (public half) |
| `GET /v1/prekeys/:identity_id` | Fetch **and consume** one prekey |
| `POST /v1/envelopes` | Queue an encrypted envelope |
| `GET /v1/envelopes/:recipient_id` | Collect (and clear) queued envelopes |

The relay crate has **no crypto dependency at all** — it moves opaque JSON.
Even a fully compromised relay cannot decrypt messages, though it can see
metadata (who receives, when, how much) and can refuse service.

## Project layout

```
crates/
  nocturne-core/    identity, bundles, prekeys, hybrid encryption + tests
  nocturne-relay/   dumb ciphertext relay (std-only HTTP, in-memory)
  nocturne-cli/     demo + identity generator
```

The core is deliberately UI-free so it can later power a mobile/desktop
app (e.g. Tauri, or UniFFI bindings for iOS/Android) without rewriting
the cryptography.

## Honest limits of v1

- **No ratchet yet.** Signal re-keys every message (Double/Triple Ratchet).
  Nocturne v1 re-keys every *first* message via one-time prekeys, but a real
  conversation needs a ratchet for forward secrecy + post-compromise
  security on every message.
- **Identity signatures are classical (Ed25519).** A future quantum
  attacker couldn't read recorded messages, but could in principle forge
  signatures in real time. Migrating identity to ML-DSA is on the roadmap.
- **Keys are memory-only.** No encrypted on-device store, backup, or
  multi-device sync yet.
- **Metadata & abuse.** No sealed-sender tokens, padding, rate limiting,
  or spam controls. Anyone who knows your ID can send you a first message.
- **Relay is a toy server.** In-memory, no TLS, no persistence.
- **`ml-kem` is pinned to the 0.2 line** (its API changed in 0.3) and, like
  most PQC libraries, has not been independently audited. Verified building
  and passing tests with `cargo test` (4 tests) on Rust stable.

## Roadmap

1. **Ratchet:** Double Ratchet + sparse ML-KEM ratchet (Signal's "Triple
   Ratchet" direction) for per-message forward secrecy.
2. **Real client:** Tauri desktop + mobile shell over `nocturne-core`,
   QR-code contact adding, safety-number verification.
3. **Key storage:** encrypted local store, passphrase/biometric unlock,
   optional encrypted backup with a recovery phrase.
4. **Relay hardening:** TLS, persistence, rate limits, envelope padding,
   prekey replenishment, push-notification wakeups without content.
5. **Groups:** sender-keys / MLS for group chats.
6. **Audit:** independent cryptographic and code review before anyone
   relies on it.

## Why hybrid instead of "pure quantum"?

ML-KEM is newer than X25519. Combining both means a flaw in either one
alone doesn't expose messages — the approach Signal, TLS 1.3 hybrid key
exchange, and most serious PQC deployments have chosen. "Quantum
encrypted" here means *resistant to quantum attacks*, not quantum
communication (no entangled photons were involved).
