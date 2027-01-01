//! Authenticator-app codes (TOTP, RFC 6238): 6 digits, 30-second steps.
use rand::{rngs::OsRng, RngCore};
use totp_rs::{Algorithm, Secret, TOTP};

/// New random secret, base32-encoded (what authenticator apps expect).
pub fn new_secret() -> String {
    let mut raw = vec![0u8; 20];
    OsRng.fill_bytes(&mut raw);
    Secret::Raw(raw).to_encoded().to_string()
}

fn build(secret_b32: &str, account: &str) -> Result<TOTP, String> {
    let bytes = Secret::Encoded(secret_b32.to_string())
        .to_bytes()
        .map_err(|e| format!("bad 2FA secret: {e:?}"))?;
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, Some("RustWallet".into()), account.into())
        .map_err(|e| e.to_string())
}

/// otpauth:// URL, which the frontend can turn into a QR code.
pub fn url(secret_b32: &str, account: &str) -> Result<String, String> {
    Ok(build(secret_b32, account)?.get_url())
}

/// Accepts the current code plus one step either side (clock drift).
pub fn verify(secret_b32: &str, code: &str) -> Result<bool, String> {
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Ok(false);
    }
    build(secret_b32, "wallet")?.check_current(code).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_code_verifies() {
        let secret = new_secret();
        let code = build(&secret, "wallet").unwrap().generate_current().unwrap();
        assert!(verify(&secret, &code).unwrap());
        assert!(!verify(&secret, "12ab56").unwrap());
        assert!(url(&secret, "rwabc").unwrap().starts_with("otpauth://totp/"));
    }
}
