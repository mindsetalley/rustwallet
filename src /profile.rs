use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

use crate::{paths, util};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Contact {
    pub name: String,
    pub address: String,
}

/// Non-secret, per-wallet data: settings and the address book.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Profile {
    pub auto_lock_secs: u64,
    pub backup_confirmed: bool,
    pub contacts: Vec<Contact>,
}

impl Default for Profile {
    fn default() -> Self {
        Self { auto_lock_secs: 300, backup_confirmed: false, contacts: vec![] }
    }
}

impl Profile {
    pub fn load() -> Result<Self, String> {
        let path = paths::profile_path();
        if !Path::new(&path).exists() {
            return Ok(Self::default());
        }
        let json = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        serde_json::from_str(&json).map_err(|e| format!("{path} is corrupted: {e}"))
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        util::write_atomic(&paths::profile_path(), json.as_bytes())
    }
}
