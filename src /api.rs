use axum::{
    extract::{Query, State},
    http::{header, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};
use tower_http::cors::CorsLayer;

use crate::{
    is_valid_address, ledger::Blockchain, read_pending, storage, transaction::SignedTransaction,
    wallet::Wallet, write_pending, CHAIN_PATH, WALLET_PATH,
};

struct AppState {
    wallet: Mutex<Option<Wallet>>, // None = locked; the key lives only in memory
    data_lock: Mutex<()>,          // one request at a time touches chain.json / pending.jsonl
}
type Shared = Arc<AppState>;

struct ApiError(StatusCode, String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

// Lets us use `?` on anything that returns Result<_, String>
impl From<String> for ApiError {
    fn from(e: String) -> Self {
        ApiError(StatusCode::BAD_REQUEST, e)
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

fn bad(msg: &str) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}

fn locked() -> ApiError {
    ApiError(StatusCode::UNAUTHORIZED, "wallet is locked".into())
}

fn current_address(s: &AppState) -> Result<String, ApiError> {
    s.wallet.lock().unwrap().as_ref().map(|w| w.address()).ok_or_else(locked)
}

#[derive(Deserialize)]
struct PasswordBody {
    password: String,
}

#[derive(Deserialize)]
struct BalanceQuery {
    address: Option<String>,
}

#[derive(Deserialize)]
struct SendBody {
    to: String,
    amount: u64,
}

async fn status(State(s): State<Shared>) -> Json<Value> {
    let address = s.wallet.lock().unwrap().as_ref().map(|w| w.address());
    Json(json!({
        "wallet_exists": Path::new(WALLET_PATH).exists(),
        "unlocked": address.is_some(),
        "address": address,
    }))
}

async fn create(State(s): State<Shared>, Json(body): Json<PasswordBody>) -> ApiResult {
    if Path::new(WALLET_PATH).exists() {
        return Err(ApiError(StatusCode::CONFLICT, "wallet already exists".into()));
    }
    if body.password.len() < 8 {
        return Err(bad("password must be at least 8 characters"));
    }
    // Argon2 is deliberately slow, so keep it off the async worker threads
    let wallet = tokio::task::spawn_blocking(move || {
        let w = Wallet::new();
        storage::save(&w, &body.password, WALLET_PATH)?;
        Ok::<Wallet, String>(w)
    })
    .await
    .map_err(|e| e.to_string())??;

    let address = wallet.address();
    *s.wallet.lock().unwrap() = Some(wallet);
    Ok(Json(json!({ "address": address })))
}

async fn unlock(State(s): State<Shared>, Json(body): Json<PasswordBody>) -> ApiResult {
    if !Path::new(WALLET_PATH).exists() {
        return Err(bad("no wallet found; create one first"));
    }
    let wallet = tokio::task::spawn_blocking(move || storage::load(WALLET_PATH, &body.password))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| ApiError(StatusCode::UNAUTHORIZED, e))?;

    let address = wallet.address();
    *s.wallet.lock().unwrap() = Some(wallet);
    Ok(Json(json!({ "address": address })))
}

async fn lock(State(s): State<Shared>) -> ApiResult {
    *s.wallet.lock().unwrap() = None;
    Ok(Json(json!({ "unlocked": false })))
}

async fn balance(State(s): State<Shared>, Query(q): Query<BalanceQuery>) -> ApiResult {
    let addr = match q.address {
        Some(a) => a,
        None => current_address(&s)?,
    };
    let _g = s.data_lock.lock().unwrap();
    let state = Blockchain::load(CHAIN_PATH)?.validate()?;
    Ok(Json(json!({
        "address": addr,
        "balance": state.balance(&addr),
        "nonce": state.nonce(&addr),
    })))
}

async fn send(State(s): State<Shared>, Json(body): Json<SendBody>) -> ApiResult {
    if !is_valid_address(&body.to) {
        return Err(bad("invalid recipient address"));
    }
    if body.amount == 0 {
        return Err(bad("amount must be greater than zero"));
    }

    let _g = s.data_lock.lock().unwrap();
    let guard = s.wallet.lock().unwrap();
    let wallet = guard.as_ref().ok_or_else(locked)?;
    let addr = wallet.address();

    let state = Blockchain::load(CHAIN_PATH)?.validate()?;
    let pending = read_pending();
    let queued: Vec<_> = pending.iter().filter(|t| t.body.from == addr).collect();
    let committed: u64 = queued.iter().map(|t| t.body.amount).sum();
    let available = state.balance(&addr).saturating_sub(committed);
    if body.amount > available {
        return Err(bad(&format!("insufficient funds: {available} available")));
    }

    let nonce = state.nonce(&addr) + queued.len() as u64;
    let tx = SignedTransaction::create(wallet, &body.to, body.amount, nonce);
    tx.verify()?;

    let response = json!({ "queued": true, "nonce": nonce, "tx": &tx });
    let mut all = pending;
    all.push(tx);
    write_pending(&all)?;
    Ok(Json(response))
}

async fn mine(State(s): State<Shared>) -> ApiResult {
    let address = current_address(&s)?;
    // Proof of work is CPU-heavy, so run it on a blocking thread
    let result = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let _g = s.data_lock.lock().unwrap();
        let mut chain = Blockchain::load(CHAIN_PATH)?;
        let pending = read_pending();
        let block = chain.mine_block(&address, &pending)?;
        chain.save(CHAIN_PATH)?;

        let state = chain.validate()?;
        let leftover: Vec<_> = pending
            .into_iter()
            .filter(|t| !block.transactions.iter().any(|b| b.signature == t.signature))
            .filter(|t| t.body.nonce >= state.nonce(&t.body.from))
            .collect();
        write_pending(&leftover)?;
        Ok(json!({ "block": block }))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(Json(result))
}

async fn get_chain(State(s): State<Shared>) -> ApiResult {
    let _g = s.data_lock.lock().unwrap();
    let chain = Blockchain::load(CHAIN_PATH)?;
    Ok(Json(json!({ "length": chain.blocks.len(), "blocks": chain.blocks })))
}

async fn get_pending(State(s): State<Shared>) -> ApiResult {
    let _g = s.data_lock.lock().unwrap();
    Ok(Json(json!({ "pending": read_pending() })))
}

pub async fn serve(port: u16) -> Result<(), String> {
    let state: Shared = Arc::new(AppState {
        wallet: Mutex::new(None),
        data_lock: Mutex::new(()),
    });

    // Only the React dev server (Vite's default port) may call this API from a browser
    let cors = CorsLayer::new()
        .allow_origin([
            "http://localhost:5173".parse::<HeaderValue>().unwrap(),
            "http://127.0.0.1:5173".parse::<HeaderValue>().unwrap(),
        ])
        .allow_methods([Method::GET, Method::POST])
        .allow_headers([header::CONTENT_TYPE]);

    let app = Router::new()
        .route("/api/status", get(status))
        .route("/api/create", post(create))
        .route("/api/unlock", post(unlock))
        .route("/api/lock", post(lock))
        .route("/api/balance", get(balance))
        .route("/api/send", post(send))
        .route("/api/mine", post(mine))
        .route("/api/chain", get(get_chain))
        .route("/api/pending", get(get_pending))
        .layer(cors)
        .with_state(state);

    // 127.0.0.1 = this machine only; nobody else on your network can reach it
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| e.to_string())?;
    println!("API listening on http://127.0.0.1:{port}");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}
