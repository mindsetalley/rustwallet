use argon2::Argon2;
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::fs;
use zeroize::Zeroize;

use crate::wallet::Wallet;

/// What actually gets written to disk. Nothing here is secret on its own.
#[derive(Serialize, Deserialize)]
struct KeyFile {
    version: u8,
    salt: String,       // hex, 16 bytes, feeds Argon2
    nonce: String,      // hex, 12 bytes, feeds ChaCha20-Poly1305
    ciphertext: String, // hex, encrypted private key + auth tag
}

/// Turn a password into a 32-byte encryption key (deliberately slow and memory-hungry).
fn derive_key(password: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn save(wallet: &Wallet, password: &str, path: &str) -> Result<(), String> {
    // Fresh random salt and nonce for every save
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let mut key = derive_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&key).map_err(|e| e.to_string())?;

    let mut secret = wallet.secret_bytes();
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), secret.as_ref())
        .map_err(|_| "encryption failed".to_string())?;

    // Wipe secrets from memory as soon as we're done with them
    secret.zeroize();
    key.zeroize();

    let file = KeyFile {
        version: 1,
        salt: hex::encode(salt),
        nonce: hex::encode(nonce_bytes),
        ciphertext: hex::encode(ciphertext),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn load(path: &str, password: &str) -> Result<Wallet, String> {
    let json = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let file: KeyFile = serde_json::from_str(&json).map_err(|e| e.to_string())?;

    let salt = hex::decode(&file.salt).map_err(|e| e.to_string())?;
    let nonce_bytes = hex::decode(&file.nonce).map_err(|e| e.to_string())?;
    let ciphertext = hex::decode(&file.ciphertext).map_err(|e| e.to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("corrupted key file (bad nonce)".into());
    }

    let mut key = derive_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&key).map_err(|e| e.to_string())?;
    key.zeroize();

    // The auth tag makes this fail if the password is wrong OR the file was altered
    let mut plain = cipher
        .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
        .map_err(|_| "wrong password or corrupted file".to_string())?;

    let mut secret: [u8; 32] = plain
        .as_slice()
        .try_into()
        .map_err(|_| "corrupted key file (bad key length)".to_string())?;
    plain.zeroize();

    let wallet = Wallet::from_secret_bytes(secret);
    secret.zeroize();
    Ok(wallet)
}
