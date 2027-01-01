# RustWallet

A self-custody wallet for a small learning blockchain (RWC), written in Rust with a React interface.

## Run it (no Node needed)

```powershell
cargo run --release -- serve
```
Open **http://127.0.0.1:3000**. The Rust server serves the prebuilt UI from `frontend/dist`.
Use `--release`: mining and password hashing are much faster.

## Develop the UI (hot reload)

Terminal 1: `cargo run --release -- serve`
Terminal 2:
```powershell
cd frontend
npm install
npm run dev          # http://localhost:5173
npm run build        # rebuilds frontend/dist for the Rust server to serve
```
The UI must run on port 5173; the server only accepts that origin.

## Try receiving coins

Run a second wallet against the same chain:
```powershell
$env:RUSTWALLET_WALLET="bob.json"
cargo run --release -- serve --port 3001     # open http://127.0.0.1:3001
```
Create Bob, copy his address, send to it from the first wallet, and watch the alerts.

## Command line

`new`, `restore`, `address`, `balance`, `send --to <addr> --amount <n>`, `mine`, `chain`, `validate`, `serve [--port N]`.
Don't use `send`/`mine` from the CLI while the server is running (they don't share a lock).

## Files

| File | Purpose |
|---|---|
| `wallet.json` | Encrypted recovery phrase (and 2FA secret). Back it up, but the 12 words are the real backup. |
| `wallet.profile.json` | Auto-lock setting, backup flag, address book |
| `chain.json`, `pending.jsonl` | The ledger and unconfirmed transactions |

## Checks

`cargo test` runs the unit tests. `checks/` has two optional Python end-to-end scripts
(backend API, and a headless-browser UI run).
