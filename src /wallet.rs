use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use sha2::{Digest, Sha256};

pub struct Wallet {
    signing_key: SigningKey, // the secret; never print or serialize this casually
}

impl Wallet {
    pub fn new() -> Self {
        Self { signing_key: SigningKey::generate(&mut OsRng) }
    }

    pub fn from_secret_bytes(bytes: [u8; 32]) -> Self {
        Self { signing_key: SigningKey::from_bytes(&bytes) }
    }

    pub fn secret_bytes(&self) -> [u8; 32] {
        self.signing_key.to_bytes()
    }

    pub fn public_key(&self) -> VerifyingKey {
        self.signing_key.verifying_key()
    }

    pub fn address(&self) -> String {
        address_from_public_key(&self.public_key())
    }

    pub fn sign(&self, message: &[u8]) -> Signature {
        self.signing_key.sign(message)
    }
}

/// Address = "rw" + first 20 bytes of SHA-256(public key), hex-encoded.
pub fn address_from_public_key(pk: &VerifyingKey) -> String {
    let hash = Sha256::digest(pk.as_bytes());
    format!("rw{}", hex::encode(&hash[..20]))
}
