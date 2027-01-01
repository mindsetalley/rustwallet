//! Encrypted wallet file (version 2).
//!
//! Inside the ciphertext: the 12-word recovery phrase and (optionally) the 2FA secret.
//! The private key itself is never stored: it is re-derived from the phrase on unlock.

use argon2::Argon2;
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305, Nonce,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::fs;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::util;

/// Everything secret. Wiped from memory when dropped.
#[derive(Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Secrets {
    pub mnemonic: String,
    pub totp_secret: Option<String>, // base32; None = 2FA off
}

/// What is written to disk. The address is public and doubles as authenticated data,
/// so editing it makes decryption fail.
#[derive(Serialize, Deserialize)]
struct KeyFile {
    version: u8,
    address: String,
    salt: String,
    nonce: String,
    ciphertext: String,
}

fn derive_key(password: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut key = Zeroizing::new([0u8; 32]);
    Argon2::default()
        .hash_password_into(password.as_bytes(), salt, &mut *key)
        .map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn save(secrets: &Secrets, address: &str, password: &str, path: &str) -> Result<(), String> {
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);

    let key = derive_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&*key).map_err(|e| e.to_string())?;

    let plain = Zeroizing::new(serde_json::to_vec(secrets).map_err(|e| e.to_string())?);
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: &plain, aad: address.as_bytes() })
        .map_err(|_| "encryption failed".to_string())?;

    let file = KeyFile {
        version: 2,
        address: address.to_string(),
        salt: hex::encode(salt),
        nonce: hex::encode(nonce),
        ciphertext: hex::encode(ciphertext),
    };
    let json = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    util::write_atomic(path, json.as_bytes())
}

pub fn load(path: &str, password: &str) -> Result<Secrets, String> {
    let json = fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let file: KeyFile = serde_json::from_str(&json)
        .map_err(|_| "unrecognised wallet file (old format? delete it and create a new wallet)".to_string())?;
    if file.version != 2 {
        return Err("unsupported wallet file version".into());
    }

    let salt = hex::decode(&file.salt).map_err(|e| e.to_string())?;
    let nonce = hex::decode(&file.nonce).map_err(|e| e.to_string())?;
    let ciphertext = hex::decode(&file.ciphertext).map_err(|e| e.to_string())?;
    if nonce.len() != 12 {
        return Err("corrupted wallet file (bad nonce)".into());
    }

    let key = derive_key(password, &salt)?;
    let cipher = ChaCha20Poly1305::new_from_slice(&*key).map_err(|e| e.to_string())?;
    let plain = Zeroizing::new(
        cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload { msg: &ciphertext, aad: file.address.as_bytes() },
            )
            .map_err(|_| "wrong password or corrupted file".to_string())?,
    );
    serde_json::from_slice(&plain).map_err(|_| "corrupted wallet contents".to_string())
}

/// The wallet's public address, readable without the password (shown on the lock screen).
pub fn peek_address(path: &str) -> Option<String> {
    let json = fs::read_to_string(path).ok()?;
    serde_json::from_str::<KeyFile>(&json).ok().map(|f| f.address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_password() {
        let path = std::env::temp_dir().join("rw_test_wallet.json");
        let path = path.to_str().unwrap();
        let s = Secrets { mnemonic: "a b c".into(), totp_secret: Some("XYZ".into()) };
        save(&s, "rwabc", "correct horse", path).unwrap();

        let back = load(path, "correct horse").unwrap();
        assert_eq!(back.mnemonic, "a b c");
        assert_eq!(back.totp_secret.as_deref(), Some("XYZ"));
        assert!(load(path, "wrong").is_err());
        assert_eq!(peek_address(path).as_deref(), Some("rwabc"));

        // Tampering with the public address must break decryption
        let edited = std::fs::read_to_string(path).unwrap().replace("rwabc", "rwabd");
        std::fs::write(path, edited).unwrap();
        assert!(load(path, "correct horse").is_err());
        let _ = std::fs::remove_file(path);
    }
}
