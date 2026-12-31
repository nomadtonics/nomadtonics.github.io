//! Nocturne CLI demo.
//!
//!   cargo run -p nocturne-cli -- demo "your message here"
//!   cargo run -p nocturne-cli -- identity "Your Name"
//!
//! `demo` creates two identities locally (no phone, no email, no
//! server account), encrypts a message with the hybrid
//! X25519 + ML-KEM-768 scheme, shows exactly what a relay would see,
//! then decrypts it on the receiving side.

use nocturne_coreclient::{decrypt_with_prekey, encrypt_to_prekey, Identity};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("identity") => {
            let name = args.get(1).map(String::as_str).unwrap_or("Anonymous");
            let identity = Identity::generate(name);
            println!("New Nocturne identity for {name} — created locally, no registration.");
            println!(
                "Your ID (share this as a QR code / invite):\n  {}\n",
                identity.id()
            );
            println!("Public bundle (safe to publish to a relay):");
            println!(
                "{}",
                serde_json::to_string_pretty(&identity.public_bundle()).expect("bundle serializes")
            );
            println!("\nPrivate keys stayed on this device and were not printed.");
        }
        Some("demo") | None => {
            let message = args
                .get(1)
                .map(String::as_str)
                .unwrap_or("Hello! No phone number was harmed in sending this message.");
            demo(message);
        }
        Some(other) => {
            eprintln!("unknown command: {other}");
            eprintln!("usage: nocturne-cli demo [message] | nocturne-cli identity [name]");
            std::process::exit(2);
        }
    }
}

fn demo(message: &str) {
    println!("=== Nocturne demo: Signal-like, no phone, no email ===\n");

    // 1) Identities are just keys generated on-device.
    let alice = Identity::generate("Alice");
    let bob = Identity::generate("Bob");
    println!("Alice ID: {}", alice.id());
    println!("Bob   ID: {}\n", bob.id());

    // 2) Bob publishes a one-time prekey so Alice can reach him offline.
    let (bob_prekey_secret, bob_prekey_public) = bob.generate_prekey();
    println!(
        "Bob published one-time prekey: {}\n",
        bob_prekey_public.prekey_id
    );

    // 3) Alice encrypts. Hybrid: X25519 + ML-KEM-768 -> HKDF -> ChaCha20-Poly1305.
    let envelope = encrypt_to_prekey(&alice, &bob.public_bundle(), &bob_prekey_public, message)
        .expect("encryption succeeds");

    println!("--- What the relay sees (and all it can ever see) ---");
    println!("recipient_id : {}", envelope.recipient_id);
    println!("prekey_id    : {}", envelope.prekey_id);
    println!(
        "mlkem_ct     : {}… ({} chars)",
        &envelope.mlkem_ciphertext[..24],
        envelope.mlkem_ciphertext.len()
    );
    println!(
        "ciphertext   : {}… ({} chars)",
        &envelope.ciphertext[..24],
        envelope.ciphertext.len()
    );
    println!("sender       : hidden inside the encrypted payload");
    println!("plaintext    : not present anywhere\n");

    // 4) Bob decrypts. The prekey secret is consumed by this call —
    //    it cannot decrypt a second message, even if stolen later.
    let (sender, text) =
        decrypt_with_prekey(&bob.id(), bob_prekey_secret, &envelope).expect("decryption succeeds");
    println!("--- Bob's device ---");
    println!("from {} ({})", sender.display_name, sender.identity_id);
    println!("message: {text}");
    assert_eq!(text, message);
    println!("\n✓ Round-trip OK. The relay only ever held ciphertext.");
}
