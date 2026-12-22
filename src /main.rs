mod storage;
mod transaction;
mod wallet;

use std::path::Path;
use wallet::Wallet;

const PATH: &str = "wallet.json";

fn main() {
    let password = rpassword::prompt_password("Password: ").unwrap();

    let wallet = if Path::new(PATH).exists() {
        match storage::load(PATH, &password) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("Error: {e}");
                return;
            }
        }
    } else {
        let w = Wallet::new();
        storage::save(&w, &password, PATH).expect("could not save wallet");
        println!("Created new wallet at {PATH}");
        w
    };

    println!("Address: {}", wallet.address());
}
