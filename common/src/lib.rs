//! Shared protocol types and constants used by client and relay.
//! No keys, no plaintext: only wire shapes both sides must agree on.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const PROTOCOL: &str = "nocturne-v1";

/// What the relay stores and forwards. Note what is *not* here:
/// no sender, no plaintext, no phone number, no email.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub version: u32,
    pub recipient_id: String,
    pub prekey_id: String,
    /// Sender's ephemeral X25519 public key (base64url).
    pub ephemeral_x25519_public_key: String,
    /// ML-KEM-768 ciphertext (base64url, 1088 bytes).
    pub mlkem_ciphertext: String,
    /// ChaCha20-Poly1305 nonce (base64url, 12 bytes).
    pub nonce: String,
    /// Encrypted payload: sender bundle + message text (base64url).
    pub ciphertext: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Canonical string signed for authenticated relay requests.
/// Shared by client (sign) and relay (verify) so they cannot drift.
pub fn relay_request_canonical(
    method: &str,
    path: &str,
    timestamp_secs: u64,
    body: &[u8],
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(body);
    format!(
        "nocturne-relay-v1\n{}\n{}\n{}\n{}",
        method.to_ascii_uppercase(),
        path,
        timestamp_secs,
        hex(&hasher.finalize())
    )
}
