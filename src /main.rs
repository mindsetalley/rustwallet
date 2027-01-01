mod api;
mod ledger;
mod node;
mod paths;
mod profile;
mod rate;
mod seed;
mod storage;
mod transaction;
mod twofa;
mod util;
mod wallet;

use clap::{Parser, Subcommand};
use ledger::Blockchain;
use paths::{wallet_path, CHAIN_PATH};
use profile::Profile;
use std::path::Path;
use storage::Secrets;
use wallet::Wallet;

#[derive(Parser)]
#[command(name = "rustwallet", about = "A learning cryptocurrency wallet")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new wallet and show its 12-word recovery phrase
    New,
    /// Restore a wallet from its recovery phrase
    Restore,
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
            ensure_no_wallet()?;
            let pw = new_password()?;
            let m = seed::generate();
            let wallet = seed::wallet_from_mnemonic(&m);
            let secrets = Secrets { mnemonic: m.to_string(), totp_secret: None };
            storage::save(&secrets, &wallet.address(), &pw, &wallet_path())?;
            Profile::default().save()?;

            println!("Wallet created at {}", wallet_path());
            println!("Address: {}\n", wallet.address());
            println!("RECOVERY PHRASE: write these 12 words on paper, in order.");
            println!("Anyone with them controls your coins; without them a lost password is unrecoverable.\n");
            for (i, w) in secrets.mnemonic.split(' ').enumerate() {
                println!("  {:>2}. {w}", i + 1);
            }
        }

        Command::Restore => {
            ensure_no_wallet()?;
            let phrase = prompt("Recovery phrase (12 words): ")?;
            let m = seed::parse(&phrase)?;
            let pw = new_password()?;
            let wallet = seed::wallet_from_mnemonic(&m);
            let secrets = Secrets { mnemonic: m.to_string(), totp_secret: None };
            storage::save(&secrets, &wallet.address(), &pw, &wallet_path())?;
            let mut profile = Profile::default();
            profile.backup_confirmed = true;
            profile.save()?;
            println!("Wallet restored. Address: {}", wallet.address());
        }

        Command::Address => match storage::peek_address(&wallet_path()) {
            Some(a) => println!("{a}"),
            None => return Err("no wallet found; run `new` first".into()),
        },

        Command::Balance { address } => {
            let addr = match address {
                Some(a) => util::normalize_address(&a),
                None => storage::peek_address(&wallet_path())
                    .ok_or("no wallet found; run `new` first")?,
            };
            let info = node::account_info(&addr)?;
            println!(
                "{addr}: {} (available {}, pending out {})",
                info.balance, info.available, info.pending_out
            );
        }

        Command::Send { to, amount } => {
            let to = util::normalize_address(&to);
            let (wallet, secrets) = unlock()?;
            if let Some(secret) = &secrets.totp_secret {
                let code = prompt("2FA code: ")?;
                if !twofa::verify(secret, &code)? {
                    return Err("invalid two-factor code".into());
                }
            }
            let tx = node::queue_transaction(&wallet, &to, amount)?;
            println!("Queued: {amount} -> {to} (nonce {})", tx.body.nonce);
        }

        Command::Mine => {
            let (wallet, _) = unlock()?;
            println!("Mining...");
            let block = node::mine(&wallet.address())?;
            println!(
                "Mined block {} with {} tx (pow nonce {})\nHash: {}",
                block.index,
                block.transactions.len(),
                block.pow_nonce,
                block.hash
            );
        }

        Command::Chain => {
            let chain = Blockchain::load(CHAIN_PATH)?;
            for b in &chain.blocks {
                println!(
                    "#{} {}...  prev {}...  miner {}  txs {}",
                    b.index,
                    &b.hash[..12],
                    &b.prev_hash[..12],
                    b.miner,
                    b.transactions.len()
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

fn ensure_no_wallet() -> Result<(), String> {
    if Path::new(&wallet_path()).exists() {
        return Err(format!(
            "{} already exists; refusing to overwrite it (move it away first)",
            wallet_path()
        ));
    }
    Ok(())
}

fn new_password() -> Result<String, String> {
    let pw = prompt("Choose a password: ")?;
    if pw.chars().count() < 8 {
        return Err("password must be at least 8 characters".into());
    }
    if pw != prompt("Confirm password: ")? {
        return Err("passwords do not match".into());
    }
    Ok(pw)
}

fn unlock() -> Result<(Wallet, Secrets), String> {
    if !Path::new(&wallet_path()).exists() {
        return Err("no wallet found; run `new` first".into());
    }
    let secrets = storage::load(&wallet_path(), &prompt("Password: ")?)?;
    let wallet = seed::wallet_from_mnemonic(&seed::parse(&secrets.mnemonic)?);
    Ok((wallet, secrets))
}
