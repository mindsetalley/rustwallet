mod ledger;
mod storage;
mod transaction;
mod wallet;
mod api;

use clap::{Parser, Subcommand};
use ledger::Blockchain;
use std::path::Path;
use std::fs;
use transaction::SignedTransaction;
use wallet::Wallet;

const WALLET_PATH: &str = "wallet.json";
const PENDING_PATH: &str = "pending.jsonl";
const CHAIN_PATH: &str = "chain.json";

#[derive(Parser)]
#[command(name = "rustwallet", about = "A learning cryptocurrency wallet")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new password-protected wallet
    New,
    /// Show this wallet's address
    Address,
    /// Show a balance (yours, or any address with --address)
    Balance {
        #[arg(long)]
        address: Option<String>,
    },
    /// Sign a transaction and queue it as pending
    Send {
        #[arg(long)]
        to: String,
        #[arg(long)]
        amount: u64,
    },
    /// Mine pending transactions into a new block (reward goes to your wallet)
    Mine,
    /// Print every block in the chain
    Chain,
    /// Verify the whole chain from genesis
    Validate,
    /// Start the local HTTP API for the web frontend
    Serve {
        #[arg(long, default_value_t = 3000)]
        port: u16,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::New => {
            if Path::new(WALLET_PATH).exists() {
                return Err(format!("{WALLET_PATH} already exists; refusing to overwrite it"));
            }
            let pw = prompt("Choose a password: ")?;
            if pw.len() < 8 {
                return Err("password must be at least 8 characters".into());
            }
            if pw != prompt("Confirm password: ")? {
                return Err("passwords do not match".into());
            }
            let wallet = Wallet::new();
            storage::save(&wallet, &pw, WALLET_PATH)?;
            println!("Wallet created at {WALLET_PATH}");
            println!("Address: {}", wallet.address());
        }

        Command::Address => println!("{}", load_wallet()?.address()),

        Command::Balance { address } => {
            let addr = match address {
                Some(a) => a,
                None => load_wallet()?.address(),
            };
            let state = Blockchain::load(CHAIN_PATH)?.validate()?;
            println!("{addr}: {}", state.balance(&addr));
        }

        Command::Send { to, amount } => {
            if !is_valid_address(&to) {
                return Err("invalid recipient address".into());
            }
            if amount == 0 {
                return Err("amount must be greater than zero".into());
            }
            let wallet = load_wallet()?;
            let addr = wallet.address();
            let state = Blockchain::load(CHAIN_PATH)?.validate()?;

            // Count what this wallet already has queued, so we don't overspend
            let queued: Vec<_> = read_pending().into_iter().filter(|t| t.body.from == addr).collect();
            let committed: u64 = queued.iter().map(|t| t.body.amount).sum();
            let available = state.balance(&addr).saturating_sub(committed);
            if amount > available {
                return Err(format!("insufficient funds: {available} available"));
            }

            let nonce = state.nonce(&addr) + queued.len() as u64;
            let tx = SignedTransaction::create(&wallet, &to, amount, nonce);
            tx.verify()?;

            let mut all = read_pending();
            all.push(tx);
            write_pending(&all)?;
            println!("Queued: {amount} -> {to} (nonce {nonce})");
        }

        Command::Mine => {
            let wallet = load_wallet()?;
            let mut chain = Blockchain::load(CHAIN_PATH)?;
            let pending = read_pending();
            println!("Mining block {} ({} pending)...", chain.blocks.len(), pending.len());

            let block = chain.mine_block(&wallet.address(), &pending)?;
            chain.save(CHAIN_PATH)?;

            // Keep pending transactions that were skipped but may still become valid
            let state = chain.validate()?;
            let leftover: Vec<_> = pending
                .into_iter()
                .filter(|t| !block.transactions.iter().any(|b| b.signature == t.signature))
                .filter(|t| t.body.nonce >= state.nonce(&t.body.from))
                .collect();
            write_pending(&leftover)?;

            println!(
                "Mined block {} with {} tx (pow nonce {})\nHash: {}",
                block.index, block.transactions.len(), block.pow_nonce, block.hash
            );
        }

        Command::Chain => {
            let chain = Blockchain::load(CHAIN_PATH)?;
            for b in &chain.blocks {
                println!(
                    "#{} {}...  prev {}...  miner {}  txs {}",
                    b.index, &b.hash[..12], &b.prev_hash[..12], b.miner, b.transactions.len()
                );
                for tx in &b.transactions {
                    println!("     {} -> {}  {}", tx.body.from, tx.body.to, tx.body.amount);
                }
            }
        }

        Command::Validate => {
            let chain = Blockchain::load(CHAIN_PATH)?; // load() validates
            println!("Chain is valid ({} blocks)", chain.blocks.len());
        }

        Command::Serve { port } => {
            tokio::runtime::Runtime::new()
                .map_err(|e| e.to_string())?
                .block_on(api::serve(port))?;
        }
    }
    Ok(())
}

fn prompt(msg: &str) -> Result<String, String> {
    rpassword::prompt_password(msg).map_err(|e| e.to_string())
}

fn load_wallet() -> Result<Wallet, String> {
    if !Path::new(WALLET_PATH).exists() {
        return Err("no wallet found; run `new` first".into());
    }
    storage::load(WALLET_PATH, &prompt("Password: ")?)
}

fn is_valid_address(addr: &str) -> bool {
    addr.len() == 42 && addr.starts_with("rw") && addr[2..].chars().all(|c| c.is_ascii_hexdigit())
}

fn read_pending() -> Vec<SignedTransaction> {
    fs::read_to_string(PENDING_PATH)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn write_pending(txs: &[SignedTransaction]) -> Result<(), String> {
    let mut out = String::new();
    for tx in txs {
        out.push_str(&serde_json::to_string(tx).map_err(|e| e.to_string())?);
        out.push('\n');
    }
    fs::write(PENDING_PATH, out).map_err(|e| e.to_string())
}
