//! Wallet-facing operations on the ledger, shared by the CLI and the HTTP API.
//! These do no locking themselves: the API holds its data lock around calls.

use serde::Serialize;
use std::fs;

use crate::{
    ledger::{Blockchain, REWARD},
    paths::{CHAIN_PATH, PENDING_PATH},
    transaction::SignedTransaction,
    util,
    wallet::Wallet,
};

pub fn read_pending() -> Vec<SignedTransaction> {
    fs::read_to_string(PENDING_PATH)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

pub fn write_pending(txs: &[SignedTransaction]) -> Result<(), String> {
    let mut out = String::new();
    for tx in txs {
        out.push_str(&serde_json::to_string(tx).map_err(|e| e.to_string())?);
        out.push('\n');
    }
    util::write_atomic(PENDING_PATH, out.as_bytes())
}

#[derive(Serialize)]
pub struct AccountInfo {
    pub address: String,
    pub balance: u64,     // confirmed on-chain
    pub pending_out: u64, // queued outgoing, not yet mined
    pub available: u64,   // balance - pending_out
    pub nonce: u64,       // confirmed transactions sent so far
}

pub fn account_info(address: &str) -> Result<AccountInfo, String> {
    let state = Blockchain::load(CHAIN_PATH)?.validate()?;
    let pending_out = read_pending()
        .iter()
        .filter(|t| t.body.from == address)
        .fold(0u64, |a, t| a.saturating_add(t.body.amount));
    let balance = state.balance(address);
    Ok(AccountInfo {
        address: address.to_string(),
        balance,
        pending_out,
        available: balance.saturating_sub(pending_out),
        nonce: state.nonce(address),
    })
}

/// Validate, sign and queue a transfer. Caller must already have authorised it.
pub fn queue_transaction(
    wallet: &Wallet,
    to: &str,
    amount: u64,
) -> Result<SignedTransaction, String> {
    if !util::is_valid_address(to) {
        return Err("invalid recipient address".into());
    }
    if amount == 0 {
        return Err("amount must be greater than zero".into());
    }
    let addr = wallet.address();
    let state = Blockchain::load(CHAIN_PATH)?.validate()?;
    let mut pending = read_pending();
    let queued = pending.iter().filter(|t| t.body.from == addr).count() as u64;
    let committed = pending
        .iter()
        .filter(|t| t.body.from == addr)
        .fold(0u64, |a, t| a.saturating_add(t.body.amount));
    let available = state.balance(&addr).saturating_sub(committed);
    if amount > available {
        return Err(format!("insufficient funds: {available} available"));
    }

    let tx = SignedTransaction::create(wallet, to, amount, state.nonce(&addr) + queued);
    tx.verify()?;
    pending.push(tx.clone());
    write_pending(&pending)?;
    Ok(tx)
}

/// Mine one block from the pending pool; the reward goes to `miner`.
pub fn mine(miner: &str) -> Result<crate::ledger::Block, String> {
    let mut chain = Blockchain::load(CHAIN_PATH)?;
    let pending = read_pending();
    let block = chain.mine_block(miner, &pending)?;
    chain.save(CHAIN_PATH)?;

    // Keep transactions that were skipped but could still become valid
    let state = chain.validate()?;
    let leftover: Vec<_> = pending
        .into_iter()
        .filter(|t| !block.transactions.iter().any(|b| b.signature == t.signature))
        .filter(|t| t.body.nonce >= state.nonce(&t.body.from))
        .collect();
    write_pending(&leftover)?;
    Ok(block)
}

#[derive(Serialize, Clone)]
pub struct HistoryItem {
    pub id: String,
    pub kind: String,   // "sent" | "received" | "mined"
    pub status: String, // "pending" | "confirmed"
    pub from: Option<String>,
    pub to: Option<String>,
    pub amount: u64,
    pub block: Option<u64>,
    pub timestamp: Option<u64>,
}

/// Every transaction touching `address`, newest first (pending ones on top).
pub fn history(address: &str) -> Result<Vec<HistoryItem>, String> {
    let chain = Blockchain::load(CHAIN_PATH)?;
    let mut items: Vec<HistoryItem> = Vec::new();

    for tx in read_pending() {
        if let Some(kind) = direction(&tx, address) {
            items.push(HistoryItem {
                id: tx.id(),
                kind: kind.into(),
                status: "pending".into(),
                from: Some(tx.body.from.clone()),
                to: Some(tx.body.to.clone()),
                amount: tx.body.amount,
                block: None,
                timestamp: None,
            });
        }
    }
    items.reverse(); // newest pending first

    for block in chain.blocks.iter().rev() {
        // within a block, show the reward last (it was created after the transfers)
        for tx in block.transactions.iter().rev() {
            if let Some(kind) = direction(tx, address) {
                items.push(HistoryItem {
                    id: tx.id(),
                    kind: kind.into(),
                    status: "confirmed".into(),
                    from: Some(tx.body.from.clone()),
                    to: Some(tx.body.to.clone()),
                    amount: tx.body.amount,
                    block: Some(block.index),
                    timestamp: Some(block.timestamp),
                });
            }
        }
        if block.miner == address {
            items.push(HistoryItem {
                id: format!("mined-{}", block.index),
                kind: "mined".into(),
                status: "confirmed".into(),
                from: None,
                to: Some(address.to_string()),
                amount: REWARD,
                block: Some(block.index),
                timestamp: Some(block.timestamp),
            });
        }
    }
    Ok(items)
}

fn direction(tx: &SignedTransaction, address: &str) -> Option<&'static str> {
    if tx.body.from == address {
        Some("sent")
    } else if tx.body.to == address {
        Some("received")
    } else {
        None
    }
}
