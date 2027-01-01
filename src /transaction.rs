use crate::wallet::{address_from_public_key, Wallet};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

/// The part that gets signed.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TxBody {
    pub from: String,
    pub to: String,
    pub amount: u64,
    pub nonce: u64, // prevents replaying the same transaction
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SignedTransaction {
    pub body: TxBody,
    pub public_key: String, // hex
    pub signature: String,  // hex
}

impl SignedTransaction {
    pub fn create(wallet: &Wallet, to: &str, amount: u64, nonce: u64) -> Self {
        let body = TxBody { from: wallet.address(), to: to.to_string(), amount, nonce };
        let payload = serde_json::to_vec(&body).unwrap();
        let sig = wallet.sign(&payload);
        Self {
            body,
            public_key: hex::encode(wallet.public_key().as_bytes()),
            signature: hex::encode(sig.to_bytes()),
        }
    }

    /// Short unique id for display and alerts (first 32 hex chars of the signature).
    pub fn id(&self) -> String {
        self.signature.chars().take(32).collect()
    }

    pub fn verify(&self) -> Result<(), String> {
        let pk_bytes: [u8; 32] = hex::decode(&self.public_key)
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|_| "bad public key length")?;
        let pk = VerifyingKey::from_bytes(&pk_bytes).map_err(|e| e.to_string())?;

        // 1. The public key must actually belong to the claimed sender.
        if address_from_public_key(&pk) != self.body.from {
            return Err("public key does not match sender address".into());
        }

        // 2. The signature must cover exactly this body.
        let sig_bytes: [u8; 64] = hex::decode(&self.signature)
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|_| "bad signature length")?;
        let sig = Signature::from_bytes(&sig_bytes);
        let payload = serde_json::to_vec(&self.body).unwrap();
        pk.verify(&payload, &sig).map_err(|_| "invalid signature".to_string())
    }
}
