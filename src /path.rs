use std::path::Path;

pub const CHAIN_PATH: &str = "chain.json";
pub const PENDING_PATH: &str = "pending.jsonl";

/// Defaults to wallet.json. Set RUSTWALLET_WALLET=bob.json to run a second wallet
/// against the same chain (handy for testing incoming payments).
pub fn wallet_path() -> String {
    std::env::var("RUSTWALLET_WALLET").unwrap_or_else(|_| "wallet.json".into())
}

/// Settings and address book live next to the wallet: wallet.json -> wallet.profile.json
pub fn profile_path() -> String {
    Path::new(&wallet_path())
        .with_extension("profile.json")
        .to_string_lossy()
        .into_owned()
}
