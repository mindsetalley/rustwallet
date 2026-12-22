mod transaction;
mod wallet;

use transaction::SignedTransaction;
use wallet::Wallet;

fn main() {
    let alice = Wallet::new();
    let bob = Wallet::new();
    println!("Alice: {}\nBob:   {}", alice.address(), bob.address());

    let mut tx = SignedTransaction::create(&alice, &bob.address(), 50, 0);
    println!("\n{}", serde_json::to_string_pretty(&tx).unwrap());
    println!("\nValid tx: {:?}", tx.verify());

    tx.body.amount = 5000; // tamper with it
    println!("Tampered: {:?}", tx.verify());
}