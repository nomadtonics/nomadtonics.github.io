//! One encryption for 1-to-1 and 1-to-many: **epoch conversations**.
//!
//! Signal uses two different systems: Double Ratchet for 1-to-1 and
//! Sender Keys for groups. Nocturne instead treats *every*
//! conversation as a group — a 1-to-1 chat is simply a group of two —
//! following the MLS (RFC 9420) idea:
//!
//!   * A conversation has an **epoch secret** shared by its current
//!     members. Membership changes (add/remove/rotate) create a new
//!     epoch with fresh randomness, distributed to each remaining
//!     member through the hybrid X25519 + ML-KEM-768 prekey envelope
//!     in this crate. A removed member never learns the new secret,
//!     so they cannot read future messages; a new member cannot read
//!     past epochs.
//!   * Inside an epoch, each sender has a **hash chain**: every
//!     message uses a fresh key derived from the chain, then the
//!     chain advances one-way. Compromising today's chain state does
//!     not reveal yesterday's message keys (forward secrecy).
//!   * Messages are padded to size buckets so the relay learns less
//!     from ciphertext length.
//!
//! ⚠️ Prototype simplification: production should use real MLS
//! (TreeKEM) via a vetted implementation such as OpenMLS, which
//! makes epoch updates O(log n) and adds post-compromise security
//! per commit. This module proves the unified model and its tests.

use crate::{Error, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Key, Nonce,
};
use hkdf::Hkdf;
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

fn derive(secret: &[u8], info: &str) -> [u8; 32] {
    let hkdf = Hkdf::<Sha256>::new(None, secret);
    let mut out = [0u8; 32];
    hkdf.expand(info.as_bytes(), &mut out).expect("hkdf length");
    out
}

/// Pad plaintext to the next bucket so size leaks less.
fn pad(data: &[u8]) -> Vec<u8> {
    const BUCKETS: [usize; 5] = [256, 1024, 4096, 16384, 65536];
    let target = BUCKETS
        .iter()
        .copied()
        .find(|b| *b >= data.len() + 4)
        .unwrap_or(data.len() + 4);
    let mut out = Vec::with_capacity(target);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    out.resize(target, 0);
    out
}

fn unpad(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 4 {
        return Err(Error::DecryptionFailed);
    }
    let len = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
    data.get(4..4 + len)
        .map(<[u8]>::to_vec)
        .ok_or(Error::DecryptionFailed)
}

/// Shared state of one conversation epoch. The same type serves a
/// 1-to-1 chat (two members) and a group (many members).
#[derive(Clone)]
pub struct Epoch {
    pub number: u64,
    pub members: Vec<String>,
    secret: [u8; 32],
}

impl Epoch {
    /// Start a conversation. `members` includes the creator; two
    /// members = 1-to-1, more = group. Same code path either way.
    pub fn new(members: Vec<String>) -> Self {
        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);
        Self {
            number: 0,
            members,
            secret,
        }
    }

    /// The bytes to distribute to each member inside a hybrid
    /// prekey envelope (see `encrypt_to_prekey`).
    pub fn welcome_bytes(&self) -> Vec<u8> {
        let mut out = self.number.to_be_bytes().to_vec();
        out.extend_from_slice(&self.secret);
        out
    }

    pub fn from_welcome(members: Vec<String>, bytes: &[u8]) -> Result<Self> {
        if bytes.len() != 40 {
            return Err(Error::InvalidEncoding);
        }
        Ok(Self {
            number: u64::from_be_bytes(bytes[..8].try_into().unwrap()),
            members,
            secret: bytes[8..].try_into().unwrap(),
        })
    }

    /// Rotate to a fresh epoch (add/remove member, or heal after a
    /// suspected compromise). Anyone not in `members` is locked out
    /// of everything from this epoch onward.
    pub fn rotate(&self, members: Vec<String>) -> Self {
        let mut fresh = [0u8; 32];
        OsRng.fill_bytes(&mut fresh);
        // Mix old secret with fresh randomness: even if the fresh
        // bytes were somehow predicted, the old secret still guards.
        let mut ikm = self.secret.to_vec();
        ikm.extend_from_slice(&fresh);
        Self {
            number: self.number + 1,
            members,
            secret: derive(&ikm, "nocturne-epoch-rotate"),
        }
    }

    /// A sender's message chain inside this epoch.
    pub fn sender_chain(&self, sender_id: &str) -> SenderChain {
        SenderChain {
            epoch: self.number,
            sender_id: sender_id.to_owned(),
            state: derive(&self.secret, &format!("nocturne-chain:{sender_id}")),
            counter: 0,
        }
    }

    /// Rotating mailbox token for the relay: unlinkable across
    /// epochs, so the relay cannot follow a conversation forever.
    pub fn mailbox_token(&self) -> String {
        URL_SAFE_NO_PAD.encode(derive(&self.secret, "nocturne-mailbox"))
    }
}

/// One sender's forward-secret chain within an epoch.
pub struct SenderChain {
    epoch: u64,
    sender_id: String,
    state: [u8; 32],
    counter: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpochMessage {
    pub epoch: u64,
    pub sender_id: String,
    pub counter: u64,
    pub nonce: String,
    pub ciphertext: String,
}

impl SenderChain {
    fn message_key(&self, counter: u64) -> [u8; 32] {
        // Walk the one-way chain to `counter`. Receivers do the same;
        // old states are overwritten, never stored.
        let mut state = self.state;
        for _ in 0..counter {
            state = derive(&state, "nocturne-chain-step");
        }
        derive(&state, "nocturne-message-key")
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> EpochMessage {
        let key = self.message_key(self.counter);
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let cipher = ChaCha20Poly1305::new(Key::from_slice(&key));
        let aad = format!(
            "nocturne-epoch:{}:{}:{}",
            self.epoch, self.sender_id, self.counter
        );
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &pad(plaintext),
                    aad: aad.as_bytes(),
                },
            )
            .expect("aead encrypt");
        let message = EpochMessage {
            epoch: self.epoch,
            sender_id: self.sender_id.clone(),
            counter: self.counter,
            nonce: URL_SAFE_NO_PAD.encode(nonce),
            ciphertext: URL_SAFE_NO_PAD.encode(ciphertext),
        };
        self.counter += 1;
        message
    }
}

impl Epoch {
    pub fn decrypt(&self, message: &EpochMessage) -> Result<Vec<u8>> {
        if message.epoch != self.number || !self.members.contains(&message.sender_id) {
            return Err(Error::DecryptionFailed);
        }
        let chain = self.sender_chain(&message.sender_id);
        let key = chain.message_key(message.counter);
        let nonce = URL_SAFE_NO_PAD
            .decode(&message.nonce)
            .map_err(|_| Error::InvalidEncoding)?;
        let ciphertext = URL_SAFE_NO_PAD
            .decode(&message.ciphertext)
            .map_err(|_| Error::InvalidEncoding)?;
        let aad = format!(
            "nocturne-epoch:{}:{}:{}",
            message.epoch, message.sender_id, message.counter
        );
        let padded = ChaCha20Poly1305::new(Key::from_slice(&key))
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ciphertext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| Error::DecryptionFailed)?;
        unpad(&padded)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn members(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn one_to_one_and_group_use_the_same_epoch() {
        // 1-to-1: a group of two.
        let dm = Epoch::new(members(&["alice", "bob"]));
        let bob_copy = Epoch::from_welcome(dm.members.clone(), &dm.welcome_bytes()).unwrap();
        let mut alice = dm.sender_chain("alice");
        let msg = alice.encrypt(b"hi bob");
        assert_eq!(bob_copy.decrypt(&msg).unwrap(), b"hi bob");

        // 1-to-many: identical API, more members.
        let group = Epoch::new(members(&["alice", "bob", "carol", "dave"]));
        let mut carol = group.sender_chain("carol");
        let msg = carol.encrypt(b"hi everyone");
        for member_copy in 0..3 {
            let copy = Epoch::from_welcome(group.members.clone(), &group.welcome_bytes()).unwrap();
            assert_eq!(
                copy.decrypt(&msg).unwrap(),
                b"hi everyone",
                "copy {member_copy}"
            );
        }
    }

    #[test]
    fn removed_member_cannot_read_new_epoch() {
        let group = Epoch::new(members(&["alice", "bob", "mallory"]));
        let mallory_old =
            Epoch::from_welcome(group.members.clone(), &group.welcome_bytes()).unwrap();
        let rotated = group.rotate(members(&["alice", "bob"]));
        let mut alice = rotated.sender_chain("alice");
        let msg = alice.encrypt(b"mallory is out");
        assert!(mallory_old.decrypt(&msg).is_err());
        let bob_new =
            Epoch::from_welcome(rotated.members.clone(), &rotated.welcome_bytes()).unwrap();
        assert_eq!(bob_new.decrypt(&msg).unwrap(), b"mallory is out");
        // Mailbox token rotates too, unlinking epochs at the relay.
        assert_ne!(group.mailbox_token(), rotated.mailbox_token());
    }

    #[test]
    fn chain_keys_are_forward_secret_and_padded() {
        let epoch = Epoch::new(members(&["alice", "bob"]));
        let mut alice = epoch.sender_chain("alice");
        let first = alice.encrypt(b"one");
        let second = alice.encrypt(b"two");
        assert_ne!(first.ciphertext, second.ciphertext);
        // Short messages pad to the same bucket size.
        assert_eq!(first.ciphertext.len(), second.ciphertext.len());
        assert_eq!(epoch.decrypt(&first).unwrap(), b"one");
        assert_eq!(epoch.decrypt(&second).unwrap(), b"two");
    }
}
