//! Recovery phrase (BIP-39) and key derivation (SLIP-0010 for Ed25519).
//!
//! phrase --PBKDF2--> 64-byte seed --HMAC-SHA512 chain--> 32-byte signing key
//! The same 12 words always produce the same wallet, on any device.

use bip39::Mnemonic;
use hmac::{Hmac, Mac};
use rand::{rngs::OsRng, RngCore};
use sha2::Sha512;
use zeroize::Zeroize;

use crate::wallet::Wallet;

type HmacSha512 = Hmac<Sha512>;
const HARDENED: u32 = 0x8000_0000;

/// m/44'/7777'/0'/0'  (44 = BIP-44 style, 7777 = our made-up coin type, account 0)
pub const PATH: [u32; 4] = [44, 7777, 0, 0];

/// A fresh 12-word phrase (128 bits of entropy from the OS random source).
pub fn generate() -> Mnemonic {
    let mut entropy = [0u8; 16];
    OsRng.fill_bytes(&mut entropy);
    let m = Mnemonic::from_entropy(&entropy).expect("16 bytes is a valid entropy length");
    entropy.zeroize();
    m
}

/// Accepts any spacing/capitalisation; rejects unknown words and bad checksums.
pub fn parse(phrase: &str) -> Result<Mnemonic, String> {
    let cleaned = phrase.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let m = Mnemonic::parse(&cleaned).map_err(|e| format!("invalid recovery phrase: {e}"))?;
    if m.word_count() != 12 {
        return Err("recovery phrase must be 12 words".into());
    }
    Ok(m)
}

pub fn wallet_from_mnemonic(m: &Mnemonic) -> Wallet {
    let mut seed = m.to_seed("");
    let mut key = slip10_ed25519(&seed, &PATH);
    seed.zeroize();
    let wallet = Wallet::from_secret_bytes(key);
    key.zeroize();
    wallet
}

/// SLIP-0010 for Ed25519: only hardened derivation is allowed.
pub fn slip10_ed25519(seed: &[u8], path: &[u32]) -> [u8; 32] {
    let mut mac = HmacSha512::new_from_slice(b"ed25519 seed").unwrap();
    mac.update(seed);
    let mut out = mac.finalize().into_bytes();
    let mut key: [u8; 32] = out[..32].try_into().unwrap();
    let mut chain: [u8; 32] = out[32..].try_into().unwrap();

    for index in path {
        let mut mac = HmacSha512::new_from_slice(&chain).unwrap();
        mac.update(&[0u8]);
        mac.update(&key);
        mac.update(&(index | HARDENED).to_be_bytes());
        out = mac.finalize().into_bytes();
        key = out[..32].try_into().unwrap();
        chain = out[32..].try_into().unwrap();
    }
    chain.zeroize();
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    // Official SLIP-0010 test vector 1 for ed25519
    #[test]
    fn slip10_vectors() {
        let seed = hex::decode("000102030405060708090a0b0c0d0e0f").unwrap();
        assert_eq!(
            hex::encode(slip10_ed25519(&seed, &[])),
            "2b4be7f19ee27bbf30c667b642d5f4aa69fd169872f8fc3059c08ebae2eb19e7"
        );
        assert_eq!(
            hex::encode(slip10_ed25519(&seed, &[0])),
            "68e0fe46dfb67e368c75379acec591dad19df3cde26e63b93a8e704f1dade7a3"
        );
    }

    #[test]
    fn same_phrase_same_wallet() {
        let m = generate();
        let a = wallet_from_mnemonic(&m);
        let b = wallet_from_mnemonic(&parse(&m.to_string().to_uppercase()).unwrap());
        assert_eq!(a.address(), b.address());
    }

    #[test]
    fn bad_phrases_rejected() {
        assert!(parse("hello world").is_err());
        // valid words, wrong checksum
        assert!(parse("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon").is_err());
        // valid 12-word phrase
        assert!(parse("abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about").is_ok());
    }
}
