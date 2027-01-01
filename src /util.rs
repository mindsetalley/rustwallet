use std::{
    fs,
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};

/// Write to a temp file, then rename over the target. A crash mid-write can
/// never leave a half-written wallet.json or chain.json behind.
pub fn write_atomic(path: &str, contents: &[u8]) -> Result<(), String> {
    let tmp = format!("{path}.tmp");
    let mut f = fs::File::create(&tmp).map_err(|e| format!("cannot write {tmp}: {e}"))?;
    f.write_all(contents).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    fs::rename(&tmp, path).map_err(|e| format!("cannot replace {path}: {e}"))
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// "rw" + 40 hex characters.
pub fn is_valid_address(addr: &str) -> bool {
    addr.len() == 42 && addr.starts_with("rw") && addr[2..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Trim and lowercase so "RW1A..." and "rw1a..." are the same address.
pub fn normalize_address(addr: &str) -> String {
    addr.trim().to_lowercase()
}

pub fn short(addr: &str) -> String {
    if addr.len() > 12 {
        format!("{}…{}", &addr[..8], &addr[addr.len() - 4..])
    } else {
        addr.to_string()
    }
}
