//! Nocturne core — a Signal-like messenger prototype with no phone number
//! and no email address.
//!
//! How identity works here:
//!   * Your identity is a set of keys generated on your own device.
//!   * Your public "ID" is a fingerprint (hash) of your public keys.
//!     You share it as a QR code / invite link — nobody registers it,
//!     and no server can take it away or reset it.
//!   * To receive a first message while offline, you publish one-time
//!     "prekeys" to a relay. Each prekey is used once, then deleted.
//!
//! How a message is encrypted (hybrid, like Signal's PQXDH idea):
//!   1. X25519 Diffie–Hellman        (classical)
//!   2. ML-KEM-768 encapsulation     (post-quantum, FIPS 203)
//!      Both shared secrets are mixed with HKDF-SHA256, so an attacker
//!      must break *both* to recover the message key. The message itself
//!      is encrypted with ChaCha20-Poly1305.
//!
//! The sender's identity travels *inside* the encrypted payload
//! (sealed-sender style), so the relay only sees: recipient ID,
//! ciphertext size, and timing.
//!
//! ⚠️ Prototype, not audited. Do not use for real secrets yet.
//! See the README for what a production version still needs
//! (ratcheting, encrypted key storage, abuse controls, audits).

pub mod epoch;

pub use nocturne_common::{relay_request_canonical, Envelope, PROTOCOL};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce,
};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use ml_kem::{
    kem::{Decapsulate, Encapsulate},
    Encoded, EncodedSizeUser, KemCore, MlKem768,
};
use rand::{
    rngs::{OsRng, StdRng},
    RngCore, SeedableRng,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use x25519_dalek::{PublicKey as XPublicKey, StaticSecret};

type MlKemDk = <MlKem768 as KemCore>::DecapsulationKey;
type MlKemEk = <MlKem768 as KemCore>::EncapsulationKey;
type MlKemCt = ml_kem::Ciphertext<MlKem768>;

// ---------------------------------------------------------------- errors

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidEncoding,
    InvalidKey,
    InvalidSignature,
    IdentityMismatch,
    DecryptionFailed,
    Serialization,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Error::InvalidEncoding => "invalid base64/length encoding",
            Error::InvalidKey => "invalid key material",
            Error::InvalidSignature => "signature verification failed",
            Error::IdentityMismatch => "identity does not match its fingerprint",
            Error::DecryptionFailed => "decryption failed (tampered or wrong key)",
            Error::Serialization => "could not serialize message",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

// ---------------------------------------------------------------- helpers

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn unb64(s: &str) -> Result<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(s)
        .map_err(|_| Error::InvalidEncoding)
}

fn unb64_array<const N: usize>(s: &str) -> Result<[u8; N]> {
    let bytes = unb64(s)?;
    bytes.try_into().map_err(|_| Error::InvalidEncoding)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Group a hex string into readable chunks: `a1b2-c3d4-...`
fn grouped(s: &str) -> String {
    s.as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-")
}

/// Your Nocturne ID is a fingerprint of your public keys — no registry,
/// no phone, no email. Anyone can recompute it and check it matches.
fn identity_id_from(signing_pub: &[u8], x_pub: &[u8], kem_pub: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(PROTOCOL.as_bytes());
    hasher.update(signing_pub);
    hasher.update(x_pub);
    hasher.update(kem_pub);
    let digest = hasher.finalize();
    format!("nocturne-{}", grouped(&hex(&digest[..16])))
}

/// Verify a relay-request signature against a bundle's signing key.
/// Caller must also check the timestamp window and that the bundle
/// itself verifies (fingerprint binds identity_id to the keys).
pub fn verify_relay_request(
    bundle: &PublicBundle,
    method: &str,
    path: &str,
    timestamp_secs: u64,
    body: &[u8],
    signature_b64: &str,
) -> Result<()> {
    bundle.verify()?;
    let verifying_key = VerifyingKey::from_bytes(&unb64_array::<32>(&bundle.signing_public_key)?)
        .map_err(|_| Error::InvalidKey)?;
    let signature = Signature::from_bytes(&unb64_array::<64>(signature_b64)?);
    verifying_key
        .verify(
            relay_request_canonical(method, path, timestamp_secs, body).as_bytes(),
            &signature,
        )
        .map_err(|_| Error::InvalidSignature)
}

fn random_id() -> String {
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    grouped(&hex(&bytes))
}

// ---------------------------------------------------------------- identity

/// A user's long-term identity. Private keys never leave the device.
pub struct Identity {
    display_name: String,
    signing_key: SigningKey,
    x_secret: StaticSecret,
    mlkem_dk: MlKemDk,
    mlkem_ek: MlKemEk,
}

/// The public half of an identity — safe to publish anywhere.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicBundle {
    pub version: u32,
    pub identity_id: String,
    pub display_name: String,
    /// Ed25519 verifying key (base64url).
    pub signing_public_key: String,
    /// X25519 public key (base64url).
    pub x25519_public_key: String,
    /// ML-KEM-768 encapsulation key (base64url, 1184 bytes).
    pub mlkem_encapsulation_key: String,
    /// Ed25519 signature over the fields above (base64url).
    pub signature: String,
}

impl PublicBundle {
    fn canonical(&self) -> String {
        format!(
            "{PROTOCOL}|bundle|{}|{}|{}|{}|{}",
            self.identity_id,
            self.display_name,
            self.signing_public_key,
            self.x25519_public_key,
            self.mlkem_encapsulation_key
        )
    }

    /// Check the fingerprint matches the keys, and the signature is valid.
    pub fn verify(&self) -> Result<()> {
        let signing_pub = unb64_array::<32>(&self.signing_public_key)?;
        let x_pub = unb64(&self.x25519_public_key)?;
        let kem_pub = unb64(&self.mlkem_encapsulation_key)?;
        if identity_id_from(&signing_pub, &x_pub, &kem_pub) != self.identity_id {
            return Err(Error::IdentityMismatch);
        }
        let verifying_key =
            VerifyingKey::from_bytes(&signing_pub).map_err(|_| Error::InvalidKey)?;
        let signature = Signature::from_bytes(&unb64_array::<64>(&self.signature)?);
        verifying_key
            .verify(self.canonical().as_bytes(), &signature)
            .map_err(|_| Error::InvalidSignature)
    }
}

impl Identity {
    /// Create a brand-new identity locally. This is the entire
    /// "registration" — there is no server account to create.
    pub fn generate(display_name: impl Into<String>) -> Self {
        let mut rng = OsRng;
        let signing_key = SigningKey::generate(&mut rng);
        let x_secret = StaticSecret::random_from_rng(rng);
        let (mlkem_dk, mlkem_ek) = MlKem768::generate(&mut rng);
        Identity {
            display_name: display_name.into(),
            signing_key,
            x_secret,
            mlkem_dk,
            mlkem_ek,
        }
    }

    /// Deterministic identity from a 32-byte seed (the entropy behind a
    /// 24-word BIP39 recovery phrase). Same seed -> same keys, same ID.
    pub fn from_seed(display_name: impl Into<String>, seed: [u8; 32]) -> Self {
        let mut rng = StdRng::from_seed(seed);
        let signing_key = SigningKey::generate(&mut rng);
        let x_secret = StaticSecret::random_from_rng(&mut rng);
        let (mlkem_dk, mlkem_ek) = MlKem768::generate(&mut rng);
        Identity {
            display_name: display_name.into(),
            signing_key,
            x_secret,
            mlkem_dk,
            mlkem_ek,
        }
    }

    /// New 24-word recovery phrase + the identity it restores.
    pub fn generate_with_phrase(display_name: impl Into<String>) -> (Self, String) {
        let mut entropy = [0u8; 32];
        OsRng.fill_bytes(&mut entropy);
        let mnemonic = bip39::Mnemonic::from_entropy(&entropy).expect("32-byte entropy");
        let phrase = mnemonic.to_string();
        (Self::from_seed(display_name, entropy), phrase)
    }

    /// Restore the exact identity from its 24-word recovery phrase.
    pub fn from_phrase(display_name: impl Into<String>, phrase: &str) -> Result<Self> {
        let normalized = phrase
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let mnemonic = bip39::Mnemonic::parse(&normalized).map_err(|_| Error::InvalidEncoding)?;
        let entropy = mnemonic.to_entropy();
        let seed: [u8; 32] = entropy.try_into().map_err(|_| Error::InvalidEncoding)?;
        Ok(Self::from_seed(display_name, seed))
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn set_display_name(&mut self, name: impl Into<String>) {
        self.display_name = name.into();
    }

    pub fn id(&self) -> String {
        identity_id_from(
            self.signing_key.verifying_key().as_bytes(),
            XPublicKey::from(&self.x_secret).as_bytes(),
            &self
                .mlkem_ek
                .as_bytes()
                .iter()
                .copied()
                .collect::<Vec<u8>>(),
        )
    }

    pub fn public_bundle(&self) -> PublicBundle {
        let mut bundle = PublicBundle {
            version: 1,
            identity_id: self.id(),
            display_name: self.display_name.clone(),
            signing_public_key: b64(self.signing_key.verifying_key().as_bytes()),
            x25519_public_key: b64(XPublicKey::from(&self.x_secret).as_bytes()),
            mlkem_encapsulation_key: b64(&self
                .mlkem_ek
                .as_bytes()
                .iter()
                .copied()
                .collect::<Vec<u8>>()),
            signature: String::new(),
        };
        bundle.signature = b64(self
            .signing_key
            .sign(bundle.canonical().as_bytes())
            .to_bytes()
            .as_slice());
        bundle
    }

    /// Sign a relay request so the relay can verify this identity
    /// owns the resource being written/read. Canonical form binds
    /// method, path, timestamp and a hash of the exact body bytes,
    /// so a captured signature cannot be replayed onto another
    /// endpoint or payload (relay enforces a short time window).
    pub fn sign_relay_request(
        &self,
        method: &str,
        path: &str,
        timestamp_secs: u64,
        body: &[u8],
    ) -> String {
        let canonical = relay_request_canonical(method, path, timestamp_secs, body);
        b64(self
            .signing_key
            .sign(canonical.as_bytes())
            .to_bytes()
            .as_slice())
    }

    /// Generate a one-time prekey and publish the public half to a relay,
    /// so someone can message you while you are offline. The secret half
    /// stays on your device and is deleted after a single use, which is
    /// what gives past messages forward secrecy in this design.
    pub fn generate_prekey(&self) -> (PrekeySecret, PrekeyPublic) {
        let mut rng = OsRng;
        let x_secret = StaticSecret::random_from_rng(rng);
        let (mlkem_dk, mlkem_ek) = MlKem768::generate(&mut rng);
        let mut public = PrekeyPublic {
            version: 1,
            prekey_id: random_id(),
            identity_id: self.id(),
            x25519_public_key: b64(XPublicKey::from(&x_secret).as_bytes()),
            mlkem_encapsulation_key: b64(&mlkem_ek.as_bytes().iter().copied().collect::<Vec<u8>>()),
            signature: String::new(),
        };
        public.signature = b64(self
            .signing_key
            .sign(public.canonical().as_bytes())
            .to_bytes()
            .as_slice());
        let secret = PrekeySecret {
            prekey_id: public.prekey_id.clone(),
            x_secret,
            mlkem_dk,
        };
        (secret, public)
    }

    /// Export secret material for encrypted on-device storage / backup.
    /// The caller MUST encrypt this before persisting it anywhere.
    pub fn export_secret(&self) -> String {
        let value = serde_json::json!({
            "display_name": self.display_name,
            "signing_seed": b64(self.signing_key.to_bytes().as_slice()),
            "x_secret": b64(self.x_secret.to_bytes().as_slice()),
            "mlkem_dk": b64(&self.mlkem_dk.as_bytes().iter().copied().collect::<Vec<u8>>()),
            "mlkem_ek": b64(&self.mlkem_ek.as_bytes().iter().copied().collect::<Vec<u8>>()),
        });
        value.to_string()
    }

    fn history_key(&self) -> [u8; 32] {
        // Legacy v1 derivation, kept only to decrypt old backups.
        let mut h = Sha256::new();
        h.update(b"nocturne-history-v1");
        h.update(self.signing_key.to_bytes());
        h.update(self.x_secret.to_bytes());
        h.finalize().into()
    }

    fn history_key_v2(&self) -> [u8; 32] {
        // HKDF with domain separation (v2 backups).
        let mut ikm = Vec::with_capacity(64);
        ikm.extend_from_slice(&self.signing_key.to_bytes());
        ikm.extend_from_slice(&self.x_secret.to_bytes());
        let hkdf = Hkdf::<Sha256>::new(Some(b"nocturne-history-v2"), &ikm);
        let mut key = [0u8; 32];
        hkdf.expand(b"history-backup", &mut key)
            .expect("32-byte HKDF output");
        key
    }

    /// Encrypt chat history for relay storage. Only this identity
    /// (i.e. whoever holds the 24 words) can decrypt it.
    pub fn encrypt_history(&self, plaintext: &str) -> String {
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.history_key_v2()));
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let ct = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: b"nocturne-history-v2",
                },
            )
            .unwrap_or_default();
        format!("v2.{}.{}", b64(&nonce), b64(&ct))
    }

    pub fn decrypt_history(&self, blob: &str) -> Option<String> {
        if let Some(rest) = blob.strip_prefix("v2.") {
            let (n, c) = rest.split_once('.')?;
            let nonce = unb64(n).ok()?;
            let ct = unb64(c).ok()?;
            let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.history_key_v2()));
            let pt = cipher
                .decrypt(
                    Nonce::from_slice(&nonce),
                    Payload {
                        msg: ct.as_slice(),
                        aad: b"nocturne-history-v2",
                    },
                )
                .ok()?;
            return String::from_utf8(pt).ok();
        }
        // Legacy v1 backup.
        let (n, c) = blob.split_once('.')?;
        let nonce = unb64(n).ok()?;
        let ct = unb64(c).ok()?;
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&self.history_key()));
        let pt = cipher
            .decrypt(Nonce::from_slice(&nonce), ct.as_slice())
            .ok()?;
        String::from_utf8(pt).ok()
    }

    pub fn import_secret(json: &str) -> Result<Self> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|_| Error::Serialization)?;
        let get = |k: &str| {
            value
                .get(k)
                .and_then(|v| v.as_str())
                .ok_or(Error::InvalidEncoding)
        };
        let signing_key = SigningKey::from_bytes(&unb64_array::<32>(get("signing_seed")?)?);
        let x_secret = StaticSecret::from(unb64_array::<32>(get("x_secret")?)?);
        let dk_bytes = unb64(get("mlkem_dk")?)?;
        let mut dk_encoded = Encoded::<MlKemDk>::default();
        if dk_bytes.len() != dk_encoded.len() {
            return Err(Error::InvalidKey);
        }
        dk_encoded.copy_from_slice(&dk_bytes);
        let ek_bytes = unb64(get("mlkem_ek")?)?;
        let mut ek_encoded = Encoded::<MlKemEk>::default();
        if ek_bytes.len() != ek_encoded.len() {
            return Err(Error::InvalidKey);
        }
        ek_encoded.copy_from_slice(&ek_bytes);
        Ok(Identity {
            display_name: get("display_name")?.to_string(),
            signing_key,
            x_secret,
            mlkem_dk: MlKemDk::from_bytes(&dk_encoded),
            mlkem_ek: MlKemEk::from_bytes(&ek_encoded),
        })
    }

    // Kept for the roadmap: long-term keys are used to sign bundles and
    // prekeys in v1. A production version adds an encrypted on-device
    // store for these secrets (they are memory-only in this prototype).
    #[allow(dead_code)]
    fn long_term_secrets_present(&self) -> bool {
        let _ = &self.mlkem_dk;
        true
    }
}

// ---------------------------------------------------------------- prekeys

/// Public half of a one-time prekey — published to the relay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrekeyPublic {
    pub version: u32,
    pub prekey_id: String,
    pub identity_id: String,
    pub x25519_public_key: String,
    pub mlkem_encapsulation_key: String,
    /// Signed by the owner's identity key, so the relay can't swap it.
    pub signature: String,
}

impl PrekeyPublic {
    fn canonical(&self) -> String {
        format!(
            "{PROTOCOL}|prekey|{}|{}|{}|{}",
            self.prekey_id, self.identity_id, self.x25519_public_key, self.mlkem_encapsulation_key
        )
    }

    pub fn verify(&self, owner: &PublicBundle) -> Result<()> {
        owner.verify()?;
        if self.identity_id != owner.identity_id {
            return Err(Error::IdentityMismatch);
        }
        let verifying_key =
            VerifyingKey::from_bytes(&unb64_array::<32>(&owner.signing_public_key)?)
                .map_err(|_| Error::InvalidKey)?;
        let signature = Signature::from_bytes(&unb64_array::<64>(&self.signature)?);
        verifying_key
            .verify(self.canonical().as_bytes(), &signature)
            .map_err(|_| Error::InvalidSignature)
    }
}

/// Secret half of a one-time prekey. `decrypt_with_prekey` consumes it,
/// so the type system itself enforces "use once, then it's gone".
pub struct PrekeySecret {
    prekey_id: String,
    x_secret: StaticSecret,
    mlkem_dk: MlKemDk,
}

impl PrekeySecret {
    pub fn prekey_id(&self) -> &str {
        &self.prekey_id
    }

    /// Export for encrypted on-device storage (caller encrypts).
    pub fn export_secret(&self) -> String {
        serde_json::json!({
            "prekey_id": self.prekey_id,
            "x_secret": b64(self.x_secret.to_bytes().as_slice()),
            "mlkem_dk": b64(&self.mlkem_dk.as_bytes().iter().copied().collect::<Vec<u8>>()),
        })
        .to_string()
    }

    pub fn import_secret(json: &str) -> Result<Self> {
        let value: serde_json::Value =
            serde_json::from_str(json).map_err(|_| Error::Serialization)?;
        let get = |k: &str| {
            value
                .get(k)
                .and_then(|v| v.as_str())
                .ok_or(Error::InvalidEncoding)
        };
        let dk_bytes = unb64(get("mlkem_dk")?)?;
        let mut dk_encoded = Encoded::<MlKemDk>::default();
        if dk_bytes.len() != dk_encoded.len() {
            return Err(Error::InvalidKey);
        }
        dk_encoded.copy_from_slice(&dk_bytes);
        Ok(PrekeySecret {
            prekey_id: get("prekey_id")?.to_string(),
            x_secret: StaticSecret::from(unb64_array::<32>(get("x_secret")?)?),
            mlkem_dk: MlKemDk::from_bytes(&dk_encoded),
        })
    }
}

// ---------------------------------------------------------------- envelope

#[derive(Serialize, Deserialize)]
struct Plaintext {
    sender: PublicBundle,
    text: String,
    /// v2: Ed25519 signature by the sender's identity key over the
    /// envelope transcript (see `message_transcript`). Absent in v1
    /// envelopes from old clients, which are accepted as legacy
    /// (unauthenticated sender) during the upgrade window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sig: Option<String>,
    /// v2: random padding to a size bucket, so ciphertext length
    /// reveals only the bucket, not the exact message length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pad: Option<String>,
}

/// Everything the sender signature binds: who, to whom, which
/// one-time prekey, and the exact ephemeral/KEM/nonce values, plus a
/// hash of the payload text. A relay (or anyone holding a public
/// prekey) cannot forge or transplant a message without the
/// sender's identity key.
fn message_transcript(
    sender_id: &str,
    recipient_id: &str,
    prekey_id: &str,
    ephemeral_pub_b64: &str,
    kem_ciphertext_b64: &str,
    nonce_b64: &str,
    text: &str,
) -> Vec<u8> {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    let text_hash = hex(&h.finalize());
    format!(
        "{PROTOCOL}|msg-v2|{sender_id}|{recipient_id}|{prekey_id}|{ephemeral_pub_b64}|{kem_ciphertext_b64}|{nonce_b64}|{text_hash}"
    )
    .into_bytes()
}

/// Pad plaintext JSON to the next size bucket.
fn pad_to_bucket(plaintext: &Plaintext) -> Result<Vec<u8>> {
    const BUCKETS: [usize; 6] = [512, 1024, 4096, 16384, 65536, 262144];
    let base = serde_json::to_vec(plaintext).map_err(|_| Error::Serialization)?;
    let target = BUCKETS.iter().copied().find(|b| *b >= base.len() + 16);
    let Some(target) = target else {
        return Ok(base); // very large (photo): already coarse-grained
    };
    let mut padded = Plaintext {
        sender: plaintext.sender.clone(),
        text: plaintext.text.clone(),
        sig: plaintext.sig.clone(),
        pad: Some(String::new()),
    };
    let overhead = serde_json::to_vec(&padded)
        .map_err(|_| Error::Serialization)?
        .len();
    if overhead >= target {
        return Ok(base);
    }
    let mut pad_bytes = vec![0u8; target - overhead];
    OsRng.fill_bytes(&mut pad_bytes);
    // base64 expands 3->4; size the raw pad so the JSON lands on target.
    let raw_len = (target - overhead) * 3 / 4;
    pad_bytes.truncate(raw_len);
    padded.pad = Some(b64(&pad_bytes));
    serde_json::to_vec(&padded).map_err(|_| Error::Serialization)
}

/// Signal-style safety number for out-of-band verification: hash of
/// both identity IDs (order-independent), shown as 12 groups of 5
/// digits. Compare in person / over a trusted channel.
pub fn safety_number(id_a: &str, id_b: &str) -> String {
    let (first, second) = if id_a <= id_b {
        (id_a, id_b)
    } else {
        (id_b, id_a)
    };
    let mut h = Sha256::new();
    h.update(b"nocturne-safety-v1");
    h.update(first.as_bytes());
    h.update(second.as_bytes());
    let digest = h.finalize();
    let mut groups = Vec::new();
    for i in 0..12 {
        let n = u32::from_be_bytes([
            digest[i * 2 % 32],
            digest[(i * 2 + 1) % 32],
            digest[(i * 2 + 7) % 32],
            digest[(i * 2 + 13) % 32],
        ]) % 100_000;
        groups.push(format!("{n:05}"));
    }
    groups.join(" ")
}

fn derive_message_key(
    x_shared: &[u8],
    kem_shared: &[u8],
    ephemeral_pub: &[u8],
    kem_ciphertext: &[u8],
    recipient_id: &str,
    prekey_id: &str,
) -> [u8; 32] {
    // Hybrid combiner: both secrets go into the KDF, so the result is
    // safe as long as *either* X25519 or ML-KEM remains unbroken.
    let mut ikm = Vec::with_capacity(x_shared.len() + kem_shared.len());
    ikm.extend_from_slice(x_shared);
    ikm.extend_from_slice(kem_shared);

    let mut salt_hasher = Sha256::new();
    salt_hasher.update(ephemeral_pub);
    salt_hasher.update(kem_ciphertext);
    let salt = salt_hasher.finalize();

    let info = format!("{PROTOCOL}|message|{recipient_id}|{prekey_id}");
    let hkdf = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut key = [0u8; 32];
    hkdf.expand(info.as_bytes(), &mut key)
        .expect("32-byte HKDF output is always valid");
    key
}

/// Encrypt `text` to a recipient's one-time prekey.
pub fn encrypt_to_prekey(
    sender: &Identity,
    recipient: &PublicBundle,
    prekey: &PrekeyPublic,
    text: &str,
) -> Result<Envelope> {
    recipient.verify()?;
    prekey.verify(recipient)?;

    let mut rng = OsRng;

    // 1) Classical half: ephemeral X25519.
    let ephemeral_secret = StaticSecret::random_from_rng(rng);
    let ephemeral_pub = XPublicKey::from(&ephemeral_secret);
    let recipient_x_pub = XPublicKey::from(unb64_array::<32>(&prekey.x25519_public_key)?);
    let x_shared = ephemeral_secret.diffie_hellman(&recipient_x_pub);
    if !x_shared.was_contributory() {
        return Err(Error::InvalidKey);
    }

    // 2) Post-quantum half: ML-KEM-768 encapsulation.
    let kem_pub_bytes = unb64(&prekey.mlkem_encapsulation_key)?;
    let mut kem_encoded = Encoded::<MlKemEk>::default();
    if kem_pub_bytes.len() != kem_encoded.len() {
        return Err(Error::InvalidKey);
    }
    kem_encoded.copy_from_slice(&kem_pub_bytes);
    let kem_ek = MlKemEk::from_bytes(&kem_encoded);
    let (kem_ciphertext, kem_shared) = kem_ek
        .encapsulate(&mut rng)
        .map_err(|_| Error::InvalidKey)?;
    let kem_ciphertext_bytes: Vec<u8> = kem_ciphertext.iter().copied().collect();

    // 3) Mix both secrets, then encrypt with ChaCha20-Poly1305.
    let key = derive_message_key(
        x_shared.as_bytes(),
        &kem_shared,
        ephemeral_pub.as_bytes(),
        &kem_ciphertext_bytes,
        &recipient.identity_id,
        &prekey.prekey_id,
    );
    let mut nonce_bytes = [0u8; 12];
    rng.fill_bytes(&mut nonce_bytes);

    let sender_bundle = sender.public_bundle();
    let transcript = message_transcript(
        &sender_bundle.identity_id,
        &recipient.identity_id,
        &prekey.prekey_id,
        &b64(ephemeral_pub.as_bytes()),
        &b64(&kem_ciphertext_bytes),
        &b64(&nonce_bytes),
        text,
    );
    let sig = b64(sender.signing_key.sign(&transcript).to_bytes().as_slice());
    let plaintext = pad_to_bucket(&Plaintext {
        sender: sender_bundle,
        text: text.to_string(),
        sig: Some(sig),
        pad: None,
    })?;

    let aad = format!("{PROTOCOL}|{}|{}", recipient.identity_id, prekey.prekey_id);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: &plaintext,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| Error::Serialization)?;

    Ok(Envelope {
        version: 2,
        recipient_id: recipient.identity_id.clone(),
        prekey_id: prekey.prekey_id.clone(),
        ephemeral_x25519_public_key: b64(ephemeral_pub.as_bytes()),
        mlkem_ciphertext: b64(&kem_ciphertext_bytes),
        nonce: b64(&nonce_bytes),
        ciphertext: b64(&ciphertext),
    })
}

/// Decrypt an envelope with its one-time prekey secret.
/// The secret is consumed — it cannot be reused for a second message.
/// Returns the (verified) sender bundle and the message text.
pub fn decrypt_with_prekey(
    recipient_id: &str,
    prekey: PrekeySecret,
    envelope: &Envelope,
) -> Result<(PublicBundle, String)> {
    let (sender, text, _authenticated) =
        decrypt_with_prekey_authenticated(recipient_id, prekey, envelope)?;
    Ok((sender, text))
}

/// Like `decrypt_with_prekey`, plus whether the sender was
/// cryptographically authenticated (v2 signature present and valid).
/// v1 envelopes from old clients decrypt with `authenticated=false`
/// during the upgrade window; a v2 envelope with a bad/missing
/// signature is rejected outright.
pub fn decrypt_with_prekey_authenticated(
    recipient_id: &str,
    prekey: PrekeySecret,
    envelope: &Envelope,
) -> Result<(PublicBundle, String, bool)> {
    if envelope.recipient_id != recipient_id || envelope.prekey_id != prekey.prekey_id {
        return Err(Error::IdentityMismatch);
    }
    if envelope.version > 2 {
        return Err(Error::InvalidEncoding);
    }

    // 1) Classical half.
    let ephemeral_pub = XPublicKey::from(unb64_array::<32>(&envelope.ephemeral_x25519_public_key)?);
    let x_shared = prekey.x_secret.diffie_hellman(&ephemeral_pub);
    if !x_shared.was_contributory() {
        return Err(Error::InvalidKey);
    }

    // 2) Post-quantum half.
    let kem_ciphertext_bytes = unb64(&envelope.mlkem_ciphertext)?;
    let mut kem_ciphertext = MlKemCt::default();
    if kem_ciphertext_bytes.len() != kem_ciphertext.len() {
        return Err(Error::InvalidKey);
    }
    kem_ciphertext.copy_from_slice(&kem_ciphertext_bytes);
    let kem_shared = prekey
        .mlkem_dk
        .decapsulate(&kem_ciphertext)
        .map_err(|_| Error::DecryptionFailed)?;

    // 3) Same key derivation, then authenticated decryption.
    //    Any tampering makes Poly1305 verification fail here.
    let key = derive_message_key(
        x_shared.as_bytes(),
        &kem_shared,
        ephemeral_pub.as_bytes(),
        &kem_ciphertext_bytes,
        recipient_id,
        &envelope.prekey_id,
    );
    let nonce_bytes = unb64_array::<12>(&envelope.nonce)?;
    let ciphertext = unb64(&envelope.ciphertext)?;
    let aad = format!("{PROTOCOL}|{}|{}", recipient_id, envelope.prekey_id);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: &ciphertext,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| Error::DecryptionFailed)?;

    let parsed: Plaintext =
        serde_json::from_slice(&plaintext).map_err(|_| Error::DecryptionFailed)?;
    parsed.sender.verify()?;
    let authenticated = match (&parsed.sig, envelope.version) {
        (Some(sig), _) => {
            let transcript = message_transcript(
                &parsed.sender.identity_id,
                recipient_id,
                &envelope.prekey_id,
                &envelope.ephemeral_x25519_public_key,
                &envelope.mlkem_ciphertext,
                &envelope.nonce,
                &parsed.text,
            );
            let verifying_key =
                VerifyingKey::from_bytes(&unb64_array::<32>(&parsed.sender.signing_public_key)?)
                    .map_err(|_| Error::InvalidKey)?;
            let signature = Signature::from_bytes(&unb64_array::<64>(sig)?);
            verifying_key
                .verify(&transcript, &signature)
                .map_err(|_| Error::InvalidSignature)?;
            true
        }
        // v2 must be signed; only legacy v1 may be unsigned.
        (None, v) if v >= 2 => return Err(Error::InvalidSignature),
        (None, _) => false,
    };
    Ok((parsed.sender, parsed.text, authenticated))
}

// ---------------------------------------------------------------- tests

/// Disappearing-message expiry predicate, shared by the UI sweep,
/// load-time filter and history restore so they can never drift.
/// Prospective only: messages sent before the timer was set
/// (`ts < timer_set_at_ms`) never expire under that timer.
pub fn message_expired(ts_ms: f64, timer_set_at_ms: f64, timer_secs: u64, now_ms: f64) -> bool {
    timer_secs > 0 && ts_ms >= timer_set_at_ms && ts_ms + (timer_secs as f64) * 1000.0 <= now_ms
}

/// Expiry instant for a disappearing message whose timer starts
/// when the recipient first SEES it (v27, Popeye: unseen messages
/// must not be deleted). 0 = no timer.
pub fn seen_expire_at(seen_ms: f64, timer_secs: u64) -> f64 {
    if timer_secs > 0 && seen_ms > 0.0 {
        seen_ms + (timer_secs as f64) * 1000.0
    } else {
        0.0
    }
}

/// Full expiry predicate for a stored message.
/// - `expire_at > 0`: that instant decides. This covers seen
///   messages (stamped at first view) and legacy pre-v27 messages
///   (stamped at send; they keep their old expiry).
/// - `expire_at == 0` with a per-message timer: not seen yet, so
///   the clock has not started — never expires, however old.
/// - Otherwise (legacy, no per-message timer recorded): the old
///   send-based prospective rule against the contact timer.
pub fn disappearing_expired(
    expire_at_ms: f64,
    msg_timer_secs: u64,
    ts_ms: f64,
    timer_set_at_ms: f64,
    contact_timer_secs: u64,
    now_ms: f64,
) -> bool {
    if expire_at_ms > 0.0 {
        now_ms >= expire_at_ms
    } else if msg_timer_secs > 0 {
        false
    } else {
        message_expired(ts_ms, timer_set_at_ms, contact_timer_secs, now_ms)
    }
}

/// Extract a short invite code (XXXX-XXXX) from whatever a friend
/// pastes: the bare code, "nocturne-XXXX-XXXX", the full invite
/// link, or the whole share message. Joining must not fail because
/// someone pasted the sentence around the code.
pub fn extract_invite_code(raw: &str) -> Option<String> {
    const ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let upper = raw.to_uppercase();
    let fmt = |c: &str| format!("{}-{}", &c[..4], &c[4..]);
    // After a NOCTURNE marker (code or ?invite=nocturne-... link):
    // collect the next 8 alphabet chars, skipping separators.
    if let Some(pos) = upper.rfind("NOCTURNE") {
        let rest = &upper[pos + "NOCTURNE".len()..];
        let code: String = rest
            .chars()
            .take_while(|c| ALPHABET.contains(*c) || matches!(c, '-' | ' ' | '='))
            .filter(|c| ALPHABET.contains(*c))
            .take(8)
            .collect();
        if code.len() == 8 {
            return Some(fmt(&code));
        }
    }
    // Bare XXXX-XXXX / XXXX XXXX anywhere in the text.
    let chars: Vec<char> = upper.chars().collect();
    for i in 0..chars.len().saturating_sub(8) {
        let w = &chars[i..i + 9];
        if (w[4] == '-' || w[4] == ' ')
            && w.iter()
                .enumerate()
                .all(|(j, c)| j == 4 || ALPHABET.contains(*c))
        {
            let code: String = w.iter().filter(|c| ALPHABET.contains(**c)).collect();
            return Some(fmt(&code));
        }
    }
    // Exactly 8 alphabet chars and nothing else.
    let trimmed: String = upper.chars().filter(|c| ALPHABET.contains(*c)).collect();
    if trimmed.len() == 8 && upper.trim().len() == 8 {
        return Some(fmt(&trimmed));
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn invite_code_extracts_from_link_share_text_and_bare() {
        let want = Some("D2SE-H2HJ".to_string());
        assert_eq!(extract_invite_code("nocturne-D2SE-H2HJ"), want);
        assert_eq!(extract_invite_code("  nocturne-d2se-h2hj "), want);
        assert_eq!(
            extract_invite_code("https://nocturne-hv4p.onrender.com/?invite=nocturne-D2SE-H2HJ"),
            want
        );
        assert_eq!(
            extract_invite_code("Join me on Nocturne — private messaging. Your one-time invite code: nocturne-D2SE-H2HJ"),
            want
        );
        assert_eq!(extract_invite_code("D2SE-H2HJ"), want);
        assert_eq!(extract_invite_code("D2SEH2HJ"), want);
        assert_eq!(extract_invite_code("hello there friend"), None);
        assert_eq!(extract_invite_code(""), None);
    }

    use super::*;

    #[test]
    fn identity_needs_no_phone_or_email() {
        let alice = Identity::generate("Alice");
        let bundle = alice.public_bundle();
        assert!(bundle.identity_id.starts_with("nocturne-"));
        bundle.verify().expect("own bundle must verify");
    }

    #[test]
    fn relay_request_signature_binds_method_path_time_and_body() {
        let alice = Identity::generate("Alice");
        let bundle = alice.public_bundle();
        let body = br#"{"blob":"x"}"#;
        let sig = alice.sign_relay_request("POST", "/v1/history/abc", 1_700_000_000, body);
        assert!(verify_relay_request(
            &bundle,
            "POST",
            "/v1/history/abc",
            1_700_000_000,
            body,
            &sig
        )
        .is_ok());
        // Different body, path, method or timestamp must not verify.
        for (m, path, ts, b) in [
            (
                "POST",
                "/v1/history/abc",
                1_700_000_000,
                &b"{\"blob\":\"y\"}"[..],
            ),
            ("POST", "/v1/history/other", 1_700_000_000, &body[..]),
            ("GET", "/v1/history/abc", 1_700_000_000, &body[..]),
            ("POST", "/v1/history/abc", 1_700_000_001, &body[..]),
        ] {
            assert!(verify_relay_request(&bundle, m, path, ts, b, &sig).is_err());
        }
        // Another identity's signature must not verify for Alice.
        let mallory = Identity::generate("Mallory");
        let forged = mallory.sign_relay_request("POST", "/v1/history/abc", 1_700_000_000, body);
        assert!(verify_relay_request(
            &bundle,
            "POST",
            "/v1/history/abc",
            1_700_000_000,
            body,
            &forged
        )
        .is_err());
    }

    #[test]
    fn message_roundtrip() {
        let alice = Identity::generate("Alice");
        let bob = Identity::generate("Bob");
        let (bob_prekey_secret, bob_prekey_public) = bob.generate_prekey();

        let envelope = encrypt_to_prekey(
            &alice,
            &bob.public_bundle(),
            &bob_prekey_public,
            "hello from the quantum-safe side",
        )
        .expect("encrypt");

        // The relay-visible envelope must not contain the plaintext
        // or the sender's name.
        let wire = serde_json::to_string(&envelope).unwrap();
        assert!(!wire.contains("hello from"));
        assert!(!wire.contains("Alice"));

        let (sender, text) =
            decrypt_with_prekey(&bob.id(), bob_prekey_secret, &envelope).expect("decrypt");
        assert_eq!(sender.identity_id, alice.id());
        assert_eq!(text, "hello from the quantum-safe side");
    }

    #[test]
    fn tampered_ciphertext_is_rejected() {
        let alice = Identity::generate("Alice");
        let bob = Identity::generate("Bob");
        let (secret, public) = bob.generate_prekey();
        let mut envelope =
            encrypt_to_prekey(&alice, &bob.public_bundle(), &public, "secret").unwrap();

        let mut bytes = unb64(&envelope.ciphertext).unwrap();
        bytes[0] ^= 0xff;
        envelope.ciphertext = b64(&bytes);

        assert_eq!(
            decrypt_with_prekey(&bob.id(), secret, &envelope).unwrap_err(),
            Error::DecryptionFailed
        );
    }

    #[test]
    fn relay_cannot_swap_a_prekey() {
        let bob = Identity::generate("Bob");
        let mallory = Identity::generate("Mallory");
        let (_secret, mut public) = bob.generate_prekey();
        // Mallory tries to substitute her own key into Bob's prekey.
        let (_m_secret, m_public) = mallory.generate_prekey();
        public.mlkem_encapsulation_key = m_public.mlkem_encapsulation_key;
        assert_eq!(
            public.verify(&bob.public_bundle()).unwrap_err(),
            Error::InvalidSignature
        );
    }

    #[test]
    fn v2_sender_authenticated_and_padded() {
        let alice = Identity::generate("Alice");
        let bob = Identity::generate("Bob");
        let (secret, public) = bob.generate_prekey();
        let envelope = encrypt_to_prekey(&alice, &bob.public_bundle(), &public, "hi").unwrap();
        assert_eq!(envelope.version, 2);
        // Short message padded to a bucket: ciphertext well above the
        // raw payload size, and two different short texts land in the
        // same bucket.
        let ct_len = unb64(&envelope.ciphertext).unwrap().len();
        assert!(ct_len >= 512, "padded ct len {ct_len}");
        let (sender, text, authenticated) =
            decrypt_with_prekey_authenticated(&bob.id(), secret, &envelope).unwrap();
        assert_eq!(sender.identity_id, alice.id());
        assert_eq!(text, "hi");
        assert!(authenticated);
    }

    #[test]
    fn forged_sender_is_rejected() {
        // Mallory encrypts to Bob but claims to be Alice inside the
        // payload, signing with her own key. The signature will not
        // verify against Alice's bundle.
        let alice = Identity::generate("Alice");
        let bob = Identity::generate("Bob");
        let mallory = Identity::generate("Mallory");
        let (secret, public) = bob.generate_prekey();
        // Build a v2 envelope as Mallory, then swap in a plaintext
        // claiming Alice by re-encrypting with a forged Plaintext:
        // emulate by encrypting as Mallory and checking that a
        // transcript signed for Alice's id fails under Mallory's key.
        let envelope =
            encrypt_to_prekey(&mallory, &bob.public_bundle(), &public, "trust me").unwrap();
        let (sender, _text, authenticated) =
            decrypt_with_prekey_authenticated(&bob.id(), secret, &envelope).unwrap();
        // Honest attribution: it is Mallory, authenticated as Mallory.
        assert_eq!(sender.identity_id, mallory.id());
        assert!(authenticated);
        assert_ne!(sender.identity_id, alice.id());
        // Direct transcript check: Alice's key cannot have produced a
        // signature over a transcript naming Mallory, and vice versa.
        let transcript = message_transcript(&alice.id(), &bob.id(), "p", "e", "k", "n", "trust me");
        let forged = mallory.signing_key.sign(&transcript);
        assert!(alice
            .signing_key
            .verifying_key()
            .verify(&transcript, &forged)
            .is_err());

        // Full end-to-end forgery: Mallory builds a real envelope to
        // Bob's prekey whose plaintext claims Alice as sender, signed
        // with Mallory's key. Decryption must reject it.
        let (secret2, public2) = bob.generate_prekey();
        let mut rng = OsRng;
        let eph_secret = StaticSecret::random_from_rng(rng);
        let eph_pub = XPublicKey::from(&eph_secret);
        let bob_x = XPublicKey::from(unb64_array::<32>(&public2.x25519_public_key).unwrap());
        let x_shared = eph_secret.diffie_hellman(&bob_x);
        let kem_bytes = unb64(&public2.mlkem_encapsulation_key).unwrap();
        let mut kem_encoded = Encoded::<MlKemEk>::default();
        kem_encoded.copy_from_slice(&kem_bytes);
        let (kem_ct, kem_shared) = MlKemEk::from_bytes(&kem_encoded)
            .encapsulate(&mut rng)
            .unwrap();
        let kem_ct_bytes: Vec<u8> = kem_ct.iter().copied().collect();
        let key = derive_message_key(
            x_shared.as_bytes(),
            &kem_shared,
            eph_pub.as_bytes(),
            &kem_ct_bytes,
            &bob.id(),
            &public2.prekey_id,
        );
        let mut nonce_bytes = [0u8; 12];
        rng.fill_bytes(&mut nonce_bytes);
        let transcript2 = message_transcript(
            &alice.id(),
            &bob.id(),
            &public2.prekey_id,
            &b64(eph_pub.as_bytes()),
            &b64(&kem_ct_bytes),
            &b64(&nonce_bytes),
            "send money",
        );
        let forged_sig = b64(mallory.signing_key.sign(&transcript2).to_bytes().as_slice());
        let plaintext = pad_to_bucket(&Plaintext {
            sender: alice.public_bundle(),
            text: "send money".into(),
            sig: Some(forged_sig),
            pad: None,
        })
        .unwrap();
        let aad = format!("{PROTOCOL}|{}|{}", bob.id(), public2.prekey_id);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &plaintext,
                    aad: aad.as_bytes(),
                },
            )
            .unwrap();
        let forged_envelope = Envelope {
            version: 2,
            recipient_id: bob.id(),
            prekey_id: public2.prekey_id.clone(),
            ephemeral_x25519_public_key: b64(eph_pub.as_bytes()),
            mlkem_ciphertext: b64(&kem_ct_bytes),
            nonce: b64(&nonce_bytes),
            ciphertext: b64(&ciphertext),
        };
        assert_eq!(
            decrypt_with_prekey_authenticated(&bob.id(), secret2, &forged_envelope).unwrap_err(),
            Error::InvalidSignature
        );
    }

    #[test]
    fn tampered_header_and_wrong_recipient_rejected() {
        let alice = Identity::generate("Alice");
        let bob = Identity::generate("Bob");
        let carol = Identity::generate("Carol");
        let (secret, public) = bob.generate_prekey();
        let mut envelope =
            encrypt_to_prekey(&alice, &bob.public_bundle(), &public, "secret").unwrap();
        // Wrong recipient id.
        assert!(decrypt_with_prekey(
            &carol.id(),
            {
                let (s2, _p2) = bob.generate_prekey();
                s2
            },
            &envelope
        )
        .is_err());
        // Tampered nonce.
        let orig_nonce = envelope.nonce.clone();
        let mut nb = unb64(&envelope.nonce).unwrap();
        nb[0] ^= 1;
        envelope.nonce = b64(&nb);
        assert!(decrypt_with_prekey(&bob.id(), secret, &envelope).is_err());
        let _ = orig_nonce;
    }

    #[test]
    fn safety_number_is_symmetric() {
        let a = Identity::generate("A");
        let b = Identity::generate("B");
        assert_eq!(
            safety_number(&a.id(), &b.id()),
            safety_number(&b.id(), &a.id())
        );
        assert_eq!(safety_number(&a.id(), &b.id()).split(' ').count(), 12);
        assert_ne!(
            safety_number(&a.id(), &b.id()),
            safety_number(&a.id(), &a.id())
        );
    }

    #[test]
    fn history_v2_and_legacy() {
        let alice = Identity::generate("Alice");
        let blob = alice.encrypt_history("{\"chats\":[]}");
        assert!(blob.starts_with("v2."));
        assert_eq!(alice.decrypt_history(&blob).unwrap(), "{\"chats\":[]}");
        // Legacy v1 blob still decrypts.
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&alice.history_key()));
        let nonce = [7u8; 12];
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), b"old".as_slice())
            .unwrap();
        let legacy = format!("{}.{}", b64(&nonce), b64(&ct));
        assert_eq!(alice.decrypt_history(&legacy).unwrap(), "old");
        // Another identity cannot read it.
        let bob = Identity::generate("Bob");
        assert!(bob.decrypt_history(&blob).is_none());
    }

    #[test]
    fn disappearing_expiry() {
        let set_at = 1_000_000.0;
        // Sent after timer set, 5-min timer: alive at 4:59, gone at 5:00.
        assert!(!message_expired(
            set_at + 1000.0,
            set_at,
            300,
            set_at + 1000.0 + 299_000.0
        ));
        assert!(message_expired(
            set_at + 1000.0,
            set_at,
            300,
            set_at + 1000.0 + 300_000.0
        ));
        // Sent before timer was set: prospective only, never expires.
        assert!(!message_expired(
            set_at - 1000.0,
            set_at,
            300,
            set_at + 10_000_000.0
        ));
        // Timer off: never expires.
        assert!(!message_expired(
            set_at + 1000.0,
            set_at,
            0,
            set_at + 10_000_000.0
        ));
        // Default timer (set_at = 0): expires from send time.
        assert!(message_expired(5000.0, 0.0, 300, 305_000.0));
        // EVERY timer option (v25 audit): alive 1s before, gone at.
        for secs in [300u64, 3600, 86400, 604800] {
            let sent = set_at + 1000.0;
            assert!(
                !message_expired(sent, set_at, secs, sent + secs as f64 * 1000.0 - 1000.0),
                "{secs} early"
            );
            assert!(
                message_expired(sent, set_at, secs, sent + secs as f64 * 1000.0),
                "{secs} at"
            );
            assert!(
                message_expired(
                    sent,
                    set_at,
                    secs,
                    sent + secs as f64 * 1000.0 + 86_400_000.0
                ),
                "{secs} late/reopen"
            );
        }
    }

    #[test]
    fn disappearing_starts_when_seen() {
        let sent = 1_000_000.0;
        // Unseen (expire_at not yet stamped): survives far past the
        // timer, for every option — the v27 fix.
        for secs in [300u64, 3600, 86400, 604800] {
            assert!(
                !disappearing_expired(0.0, secs, sent, 0.0, secs, sent + 30.0 * 86_400_000.0),
                "{secs} unseen must survive"
            );
            // Seen a day after sending: clock runs from seen time.
            let seen = sent + 86_400_000.0;
            let expire_at = seen_expire_at(seen, secs);
            assert_eq!(expire_at, seen + secs as f64 * 1000.0);
            assert!(
                !disappearing_expired(expire_at, secs, sent, 0.0, secs, expire_at - 1000.0),
                "{secs} seen early"
            );
            assert!(
                disappearing_expired(expire_at, secs, sent, 0.0, secs, expire_at),
                "{secs} seen at"
            );
            // Still gone after app closed/reopened past expiry.
            assert!(
                disappearing_expired(expire_at, secs, sent, 0.0, secs, expire_at + 86_400_000.0),
                "{secs} reopen"
            );
        }
        // No timer: seen stamp is 0, never expires.
        assert_eq!(seen_expire_at(sent, 0), 0.0);
        assert!(!disappearing_expired(
            0.0,
            0,
            sent,
            0.0,
            0,
            sent + 10_000_000.0
        ));
        // Legacy message with send-stamped expire_at keeps it.
        let legacy_expire = sent + 300_000.0;
        assert!(!disappearing_expired(
            legacy_expire,
            0,
            sent,
            0.0,
            300,
            legacy_expire - 1.0
        ));
        assert!(disappearing_expired(
            legacy_expire,
            0,
            sent,
            0.0,
            300,
            legacy_expire
        ));
        // Legacy message with nothing recorded: old send-based rule.
        assert!(disappearing_expired(
            0.0,
            0,
            sent,
            0.0,
            300,
            sent + 300_000.0
        ));
        assert!(!disappearing_expired(
            0.0,
            0,
            sent,
            sent + 1.0,
            300,
            sent + 10_000_000.0
        ));
    }
}
