use crate::transaction::SignedTransaction;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub const DIFFICULTY: usize = 4; // hash must start with this many hex zeros
pub const REWARD: u64 = 50;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Block {
    pub index: u64,
    pub timestamp: u64,
    pub prev_hash: String,
    pub miner: String, // address that receives the reward
    pub transactions: Vec<SignedTransaction>,
    pub pow_nonce: u64, // the number miners vary to find a valid hash
    pub hash: String,
}

impl Block {
    pub fn compute_hash(&self) -> String {
        let data = serde_json::to_vec(&(
            self.index,
            self.timestamp,
            &self.prev_hash,
            &self.miner,
            &self.transactions,
            self.pow_nonce,
        ))
        .unwrap();
        hex::encode(Sha256::digest(data))
    }

    fn meets_difficulty(hash: &str) -> bool {
        hash.starts_with(&"0".repeat(DIFFICULTY))
    }
}

/// Fixed contents (timestamp 0), so every copy of the chain agrees on block 0.
fn genesis() -> Block {
    let mut b = Block {
        index: 0,
        timestamp: 0,
        prev_hash: "0".repeat(64),
        miner: "genesis".into(),
        transactions: vec![],
        pow_nonce: 0,
        hash: String::new(),
    };
    b.hash = b.compute_hash();
    b
}

/// Balances and nonces at some point in the chain, built by replaying blocks.
#[derive(Default, Clone)]
pub struct State {
    balances: HashMap<String, u64>,
    nonces: HashMap<String, u64>,
}

impl State {
    pub fn balance(&self, addr: &str) -> u64 {
        *self.balances.get(addr).unwrap_or(&0)
    }

    pub fn nonce(&self, addr: &str) -> u64 {
        *self.nonces.get(addr).unwrap_or(&0)
    }

    pub fn apply_tx(&mut self, tx: &SignedTransaction) -> Result<(), String> {
        tx.verify()?;
        let (from, to, amount) = (&tx.body.from, &tx.body.to, tx.body.amount);

        let expected = self.nonce(from);
        if tx.body.nonce != expected {
            return Err(format!("bad nonce: expected {expected}, got {}", tx.body.nonce));
        }
        if amount == 0 {
            return Err("zero amount".into());
        }

        let from_bal = self.balances.entry(from.clone()).or_insert(0);
        if *from_bal < amount {
            return Err(format!("insufficient funds: {from} has {from_bal}, needs {amount}"));
        }
        *from_bal -= amount;

        let to_bal = self.balances.entry(to.clone()).or_insert(0);
        *to_bal = to_bal.checked_add(amount).ok_or("balance overflow")?;

        self.nonces.insert(from.clone(), expected + 1);
        Ok(())
    }

    fn apply_block(&mut self, block: &Block) -> Result<(), String> {
        for tx in &block.transactions {
            self.apply_tx(tx)?;
        }
        *self.balances.entry(block.miner.clone()).or_insert(0) += REWARD;
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct Blockchain {
    pub blocks: Vec<Block>,
}

impl Blockchain {
    pub fn load(path: &str) -> Result<Self, String> {
        if !Path::new(path).exists() {
            let chain = Self { blocks: vec![genesis()] };
            chain.save(path)?;
            return Ok(chain);
        }
        let json = fs::read_to_string(path).map_err(|e| e.to_string())?;
        let chain: Self = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        chain.validate()?; // never trust a file blindly
        Ok(chain)
    }

    pub fn save(&self, path: &str) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }

    /// Check the entire chain from genesis and return the resulting state.
    pub fn validate(&self) -> Result<State, String> {
        let g = genesis();
        match self.blocks.first() {
            Some(b) if b.hash == g.hash && b.compute_hash() == g.hash => {}
            _ => return Err("invalid genesis block".into()),
        }

        let mut state = State::default();
        for i in 1..self.blocks.len() {
            let (prev, block) = (&self.blocks[i - 1], &self.blocks[i]);
            if block.index != i as u64 {
                return Err(format!("block {i}: wrong index"));
            }
            if block.prev_hash != prev.hash {
                return Err(format!("block {i}: does not link to previous block"));
            }
            if block.hash != block.compute_hash() {
                return Err(format!("block {i}: contents do not match hash (tampered?)"));
            }
            if !Block::meets_difficulty(&block.hash) {
                return Err(format!("block {i}: insufficient proof of work"));
            }
            state.apply_block(block).map_err(|e| format!("block {i}: {e}"))?;
        }
        Ok(state)
    }

    /// Mine a block from whichever pending transactions are currently valid.
    pub fn mine_block(
        &mut self,
        miner: &str,
        pending: &[SignedTransaction],
    ) -> Result<Block, String> {
        let mut state = self.validate()?;
        let mut included = Vec::new();
        for tx in pending {
            let mut trial = state.clone();
            if trial.apply_tx(tx).is_ok() {
                state = trial;
                included.push(tx.clone());
            }
        }

        let prev = self.blocks.last().unwrap();
        let mut block = Block {
            index: prev.index + 1,
            timestamp: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs(),
            prev_hash: prev.hash.clone(),
            miner: miner.to_string(),
            transactions: included,
            pow_nonce: 0,
            hash: String::new(),
        };
        loop {
            block.hash = block.compute_hash();
            if Block::meets_difficulty(&block.hash) {
                break;
            }
            block.pow_nonce += 1;
        }
        self.blocks.push(block.clone());
        Ok(block)
    }
}
