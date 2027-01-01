use axum::{
    extract::{Path as UrlPath, Query, Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};
use zeroize::Zeroizing;

use crate::{
    ledger::{Blockchain, REWARD},
    node::{self, HistoryItem},
    paths::{self, CHAIN_PATH},
    profile::{Contact, Profile},
    rate, seed,
    storage::{self, Secrets},
    twofa,
    util::{is_valid_address, normalize_address, now_secs, short},
    wallet::Wallet,
};

// ───────────────────────── errors ─────────────────────────

struct ApiError {
    status: StatusCode,
    msg: String,
    code: Option<&'static str>, // machine-readable, so the UI can react (e.g. show a 2FA box)
}

impl ApiError {
    fn new(status: StatusCode, msg: impl Into<String>) -> Self {
        Self { status, msg: msg.into(), code: None }
    }
    fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.msg, "code": self.code }))).into_response()
    }
}

// Lets `?` turn the String errors from the wallet/ledger code into HTTP 400s
impl From<String> for ApiError {
    fn from(e: String) -> Self {
        ApiError::new(StatusCode::BAD_REQUEST, e)
    }
}

type ApiResult = Result<Json<Value>, ApiError>;

fn bad(msg: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, msg)
}

fn locked() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "wallet is locked").with_code("locked")
}

// ───────────────────────── shared state ─────────────────────────

struct Session {
    wallet: Wallet,
    totp_secret: Option<String>,
}

#[derive(Default)]
struct Throttle {
    fails: u32,
    until: Option<Instant>,
}

#[derive(Serialize, Clone)]
struct Event {
    id: u64,
    kind: String,
    message: String,
    amount: u64,
    counterparty: Option<String>,
    block: Option<u64>,
    timestamp: u64,
}

#[derive(Default)]
struct Watch {
    address: Option<String>,
    seen: HashMap<String, String>, // history item id -> "pending" | "confirmed"
    next_id: u64,
    events: Vec<Event>,
}

struct AppState {
    session: Mutex<Option<Session>>, // None = locked; the key lives only in memory
    pending_2fa: Mutex<Option<String>>, // 2FA secret being set up, not yet confirmed
    last_activity: Mutex<Instant>,
    auto_lock_secs: AtomicU64,
    throttle: Mutex<Throttle>,
    used_codes: Mutex<Vec<(String, Instant)>>,
    watch: Mutex<Watch>,
    data_lock: Mutex<()>, // one request at a time touches the chain/pending/profile files
    hosts: Vec<String>,
    origins: Vec<String>,
}
type Shared = Arc<AppState>;

const MAX_FAILS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);

impl AppState {
    fn address(&self) -> Option<String> {
        self.session.lock().unwrap().as_ref().map(|s| s.wallet.address())
    }

    fn require_address(&self) -> Result<String, ApiError> {
        self.address().ok_or_else(locked)
    }

    fn touch(&self) {
        *self.last_activity.lock().unwrap() = Instant::now();
    }

    /// Drop the key from memory and forget everything tied to the session.
    fn lock_wallet(&self) {
        *self.session.lock().unwrap() = None;
        *self.pending_2fa.lock().unwrap() = None;
        *self.watch.lock().unwrap() = Watch::default();
    }

    fn lockout_secs(&self) -> u64 {
        let t = self.throttle.lock().unwrap();
        match t.until {
            Some(u) if u > Instant::now() => (u - Instant::now()).as_secs() + 1,
            _ => 0,
        }
    }

    fn check_throttle(&self) -> Result<(), ApiError> {
        let secs = self.lockout_secs();
        if secs > 0 {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                format!("too many failed attempts; try again in {secs}s"),
            )
            .with_code("throttled"));
        }
        Ok(())
    }

    fn record_failure(&self) {
        let mut t = self.throttle.lock().unwrap();
        t.fails += 1;
        if t.fails >= MAX_FAILS {
            t.fails = 0;
            t.until = Some(Instant::now() + LOCKOUT);
        }
    }

    fn record_success(&self) {
        *self.throttle.lock().unwrap() = Throttle::default();
    }
}

fn begin_session(s: &AppState, wallet: Wallet, totp_secret: Option<String>) {
    s.lock_wallet();
    *s.session.lock().unwrap() = Some(Session { wallet, totp_secret });
    s.touch();
}

fn wallet_from_secrets(secrets: &Secrets) -> Result<Wallet, String> {
    Ok(seed::wallet_from_mnemonic(&seed::parse(&secrets.mnemonic)?))
}

fn words(phrase: &str) -> Vec<&str> {
    phrase.split(' ').collect()
}

fn validate_new_password(p: &str) -> Result<(), ApiError> {
    let n = p.chars().count();
    if n < 8 {
        return Err(bad("password must be at least 8 characters"));
    }
    if n > 256 {
        return Err(bad("password is too long"));
    }
    Ok(())
}

/// Re-check the password against the wallet file (Argon2 is slow, so off the async threads).
async fn verify_password(s: &Shared, password: String) -> Result<Secrets, ApiError> {
    s.check_throttle()?;
    let path = paths::wallet_path();
    let result = tokio::task::spawn_blocking(move || storage::load(&path, &password))
        .await
        .map_err(|e| e.to_string())?;
    match result {
        Ok(secrets) => {
            s.record_success();
            Ok(secrets)
        }
        Err(e) => {
            s.record_failure();
            Err(ApiError::new(StatusCode::UNAUTHORIZED, e).with_code("wrong_password"))
        }
    }
}

/// If 2FA is on, a valid, not-yet-used authenticator code is required.
fn check_second_factor(
    s: &AppState,
    secret: &Option<String>,
    code: Option<&str>,
) -> Result<(), ApiError> {
    let Some(secret) = secret else { return Ok(()) };
    s.check_throttle()?;
    let code = code.map(str::trim).filter(|c| !c.is_empty()).ok_or_else(|| {
        ApiError::new(StatusCode::UNAUTHORIZED, "two-factor code required").with_code("totp_required")
    })?;

    {
        let mut used = s.used_codes.lock().unwrap();
        used.retain(|(_, t)| t.elapsed() < Duration::from_secs(90));
        if used.iter().any(|(c, _)| c == code) {
            return Err(ApiError::new(
                StatusCode::UNAUTHORIZED,
                "that code was already used; wait for the next one",
            )
            .with_code("totp_invalid"));
        }
    }
    if !twofa::verify(secret, code)? {
        s.record_failure();
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid two-factor code")
            .with_code("totp_invalid"));
    }
    s.used_codes.lock().unwrap().push((code.to_string(), Instant::now()));
    Ok(())
}

// ───────────────────────── wallet lifecycle ─────────────────────────

#[derive(Deserialize)]
struct PasswordBody {
    password: String,
}

async fn status(State(s): State<Shared>) -> Json<Value> {
    let path = paths::wallet_path();
    let (unlocked, address, totp) = {
        let g = s.session.lock().unwrap();
        match g.as_ref() {
            Some(sess) => (true, Some(sess.wallet.address()), Some(sess.totp_secret.is_some())),
            None => (false, storage::peek_address(&path), None),
        }
    };
    let auto_lock = s.auto_lock_secs.load(Ordering::Relaxed);
    let remaining = unlocked
        .then(|| auto_lock.saturating_sub(s.last_activity.lock().unwrap().elapsed().as_secs()));
    let backup_confirmed = Profile::load().map(|p| p.backup_confirmed).unwrap_or(false);
    Json(json!({
        "wallet_exists": Path::new(&path).exists(),
        "unlocked": unlocked,
        "address": address,
        "totp_enabled": totp,
        "backup_confirmed": backup_confirmed,
        "auto_lock_secs": auto_lock,
        "seconds_until_lock": remaining,
        "locked_out_secs": s.lockout_secs(),
    }))
}

async fn create(State(s): State<Shared>, Json(b): Json<PasswordBody>) -> ApiResult {
    let path = paths::wallet_path();
    if Path::new(&path).exists() {
        return Err(ApiError::new(StatusCode::CONFLICT, "a wallet already exists")
            .with_code("wallet_exists"));
    }
    validate_new_password(&b.password)?;

    let (wallet, phrase) = tokio::task::spawn_blocking(
        move || -> Result<(Wallet, Zeroizing<String>), String> {
            let m = seed::generate();
            let wallet = seed::wallet_from_mnemonic(&m);
            let secrets = Secrets { mnemonic: m.to_string(), totp_secret: None };
            storage::save(&secrets, &wallet.address(), &b.password, &path)?;
            Ok((wallet, Zeroizing::new(secrets.mnemonic.clone())))
        },
    )
    .await
    .map_err(|e| e.to_string())??;

    {
        let _g = s.data_lock.lock().unwrap();
        Profile::default().save()?;
    }
    let address = wallet.address();
    begin_session(&s, wallet, None);
    // The only time the phrase is sent unprompted: the UI must make the user write it down.
    Ok(Json(json!({ "address": address, "mnemonic": words(&phrase) })))
}

#[derive(Deserialize)]
struct RestoreBody {
    mnemonic: String,
    password: String,
    #[serde(default)]
    confirm_replace: bool,
}

async fn restore(State(s): State<Shared>, Json(b): Json<RestoreBody>) -> ApiResult {
    let m = seed::parse(&b.mnemonic)?;
    validate_new_password(&b.password)?;
    let path = paths::wallet_path();

    if Path::new(&path).exists() {
        if !b.confirm_replace {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "a wallet already exists; set confirm_replace to replace it (it will be backed up)",
            )
            .with_code("wallet_exists"));
        }
        let backup = format!("{path}.bak.{}", now_secs());
        std::fs::rename(&path, &backup).map_err(|e| e.to_string())?;
    }

    let wallet = tokio::task::spawn_blocking(move || -> Result<Wallet, String> {
        let wallet = seed::wallet_from_mnemonic(&m);
        let secrets = Secrets { mnemonic: m.to_string(), totp_secret: None };
        storage::save(&secrets, &wallet.address(), &b.password, &path)?;
        Ok(wallet)
    })
    .await
    .map_err(|e| e.to_string())??;

    {
        let _g = s.data_lock.lock().unwrap();
        let mut profile = Profile::load().unwrap_or_default();
        profile.backup_confirmed = true; // they obviously have the phrase
        profile.save()?;
    }
    let address = wallet.address();
    begin_session(&s, wallet, None);
    Ok(Json(json!({ "address": address })))
}

async fn unlock(State(s): State<Shared>, Json(b): Json<PasswordBody>) -> ApiResult {
    if !Path::new(&paths::wallet_path()).exists() {
        return Err(bad("no wallet found; create one first"));
    }
    let secrets = verify_password(&s, b.password).await?;
    let wallet = wallet_from_secrets(&secrets)?;
    let address = wallet.address();
    begin_session(&s, wallet, secrets.totp_secret.clone());
    Ok(Json(json!({ "address": address })))
}

async fn lock(State(s): State<Shared>) -> ApiResult {
    s.lock_wallet();
    Ok(Json(json!({ "unlocked": false })))
}

#[derive(Deserialize)]
struct RevealBody {
    password: String,
    totp_code: Option<String>,
}

async fn reveal_seed(State(s): State<Shared>, Json(b): Json<RevealBody>) -> ApiResult {
    s.require_address()?;
    let secrets = verify_password(&s, b.password).await?;
    check_second_factor(&s, &secrets.totp_secret, b.totp_code.as_deref())?;
    Ok(Json(json!({ "mnemonic": words(&secrets.mnemonic) })))
}

async fn backup_confirmed(State(s): State<Shared>) -> ApiResult {
    s.require_address()?;
    let _g = s.data_lock.lock().unwrap();
    let mut profile = Profile::load()?;
    profile.backup_confirmed = true;
    profile.save()?;
    Ok(Json(json!({ "backup_confirmed": true })))
}

#[derive(Deserialize)]
struct ChangePasswordBody {
    old_password: String,
    new_password: String,
    totp_code: Option<String>,
}

async fn change_password(State(s): State<Shared>, Json(b): Json<ChangePasswordBody>) -> ApiResult {
    let address = s.require_address()?;
    validate_new_password(&b.new_password)?;
    let secrets = verify_password(&s, b.old_password).await?;
    check_second_factor(&s, &secrets.totp_secret, b.totp_code.as_deref())?;

    let path = paths::wallet_path();
    let new_password = b.new_password;
    tokio::task::spawn_blocking(move || storage::save(&secrets, &address, &new_password, &path))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Json(json!({ "changed": true })))
}

// ───────────────────────── two-factor ─────────────────────────

async fn twofa_setup(State(s): State<Shared>, Json(b): Json<PasswordBody>) -> ApiResult {
    let address = s.require_address()?;
    let secrets = verify_password(&s, b.password).await?;
    if secrets.totp_secret.is_some() {
        return Err(ApiError::new(StatusCode::CONFLICT, "two-factor is already enabled"));
    }
    let secret = twofa::new_secret();
    let url = twofa::url(&secret, &address)?;
    *s.pending_2fa.lock().unwrap() = Some(secret.clone());
    Ok(Json(json!({ "secret": secret, "otpauth_url": url })))
}

#[derive(Deserialize)]
struct PasswordCodeBody {
    password: String,
    code: String,
}

async fn twofa_enable(State(s): State<Shared>, Json(b): Json<PasswordCodeBody>) -> ApiResult {
    let address = s.require_address()?;
    let pending = s
        .pending_2fa
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| bad("start two-factor setup first"))?;
    let mut secrets = verify_password(&s, b.password.clone()).await?;

    s.check_throttle()?;
    if !twofa::verify(&pending, &b.code)? {
        s.record_failure();
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "invalid two-factor code")
            .with_code("totp_invalid"));
    }
    s.used_codes.lock().unwrap().push((b.code.trim().to_string(), Instant::now()));

    secrets.totp_secret = Some(pending.clone());
    let path = paths::wallet_path();
    let password = b.password;
    tokio::task::spawn_blocking(move || storage::save(&secrets, &address, &password, &path))
        .await
        .map_err(|e| e.to_string())??;

    if let Some(sess) = s.session.lock().unwrap().as_mut() {
        sess.totp_secret = Some(pending);
    }
    *s.pending_2fa.lock().unwrap() = None;
    Ok(Json(json!({ "totp_enabled": true })))
}

async fn twofa_disable(State(s): State<Shared>, Json(b): Json<PasswordCodeBody>) -> ApiResult {
    let address = s.require_address()?;
    let mut secrets = verify_password(&s, b.password.clone()).await?;
    if secrets.totp_secret.is_none() {
        return Err(ApiError::new(StatusCode::CONFLICT, "two-factor is not enabled"));
    }
    check_second_factor(&s, &secrets.totp_secret, Some(&b.code))?;

    secrets.totp_secret = None;
    let path = paths::wallet_path();
    let password = b.password;
    tokio::task::spawn_blocking(move || storage::save(&secrets, &address, &password, &path))
        .await
        .map_err(|e| e.to_string())??;

    if let Some(sess) = s.session.lock().unwrap().as_mut() {
        sess.totp_secret = None;
    }
    Ok(Json(json!({ "totp_enabled": false })))
}

// ───────────────────────── money ─────────────────────────

#[derive(Deserialize)]
struct BalanceQuery {
    address: Option<String>,
}

async fn balance(State(s): State<Shared>, Query(q): Query<BalanceQuery>) -> ApiResult {
    let addr = match q.address {
        Some(a) => {
            let a = normalize_address(&a);
            if !is_valid_address(&a) {
                return Err(bad("invalid address"));
            }
            a
        }
        None => s.require_address()?,
    };
    let info = {
        let _g = s.data_lock.lock().unwrap();
        node::account_info(&addr)?
    };
    let price = rate::price_now();
    let usd = |coins: u64| (coins as f64 * price * 100.0).round() / 100.0;
    let mut v = serde_json::to_value(&info).map_err(|e| e.to_string())?;
    v["fiat"] = json!({
        "currency": rate::CURRENCY,
        "simulated": true,
        "price": price,
        "balance_value": usd(info.balance),
        "available_value": usd(info.available),
    });
    Ok(Json(v))
}

#[derive(Deserialize)]
struct SendBody {
    to: String,
    amount: u64,
    password: String,      // re-entered for every send
    totp_code: Option<String>, // required when 2FA is on
}

async fn send(State(s): State<Shared>, Json(b): Json<SendBody>) -> ApiResult {
    s.require_address()?;
    let to = normalize_address(&b.to);
    if !is_valid_address(&to) {
        return Err(bad("invalid recipient address"));
    }
    if b.amount == 0 {
        return Err(bad("amount must be greater than zero"));
    }

    // Authorise first: password, then authenticator code
    let secrets = verify_password(&s, b.password).await?;
    check_second_factor(&s, &secrets.totp_secret, b.totp_code.as_deref())?;
    drop(secrets);

    let tx = {
        let _g = s.data_lock.lock().unwrap();
        let guard = s.session.lock().unwrap();
        let sess = guard.as_ref().ok_or_else(locked)?; // may have auto-locked meanwhile
        node::queue_transaction(&sess.wallet, &to, b.amount)?
    };
    Ok(Json(json!({ "queued": true, "nonce": tx.body.nonce, "tx": tx })))
}

async fn mine(State(s): State<Shared>) -> ApiResult {
    let address = s.require_address()?;
    let s2 = s.clone();
    // Proof of work is CPU-heavy, so it runs on a blocking thread
    let block = tokio::task::spawn_blocking(move || {
        let _g = s2.data_lock.lock().unwrap();
        node::mine(&address)
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(Json(json!({ "block": block, "reward": REWARD })))
}

async fn history(State(s): State<Shared>) -> ApiResult {
    let address = s.require_address()?;
    let items = {
        let _g = s.data_lock.lock().unwrap();
        node::history(&address)?
    };
    Ok(Json(json!({ "items": items })))
}

async fn get_chain(State(s): State<Shared>) -> ApiResult {
    let _g = s.data_lock.lock().unwrap();
    let chain = Blockchain::load(CHAIN_PATH)?;
    Ok(Json(json!({ "length": chain.blocks.len(), "blocks": chain.blocks })))
}

async fn get_pending(State(s): State<Shared>) -> ApiResult {
    let _g = s.data_lock.lock().unwrap();
    Ok(Json(json!({ "pending": node::read_pending() })))
}

async fn get_rate() -> Json<Value> {
    Json(rate::snapshot())
}

// ───────────────────────── address book ─────────────────────────

#[derive(Deserialize)]
struct ContactBody {
    name: String,
    address: String,
}

async fn list_contacts(State(s): State<Shared>) -> ApiResult {
    s.require_address()?;
    let _g = s.data_lock.lock().unwrap();
    Ok(Json(json!({ "contacts": Profile::load()?.contacts })))
}

async fn add_contact(State(s): State<Shared>, Json(b): Json<ContactBody>) -> ApiResult {
    s.require_address()?;
    let name = b.name.trim().to_string();
    let address = normalize_address(&b.address);
    if name.is_empty() || name.chars().count() > 40 {
        return Err(bad("name must be 1 to 40 characters"));
    }
    if !is_valid_address(&address) {
        return Err(bad("invalid address"));
    }

    let _g = s.data_lock.lock().unwrap();
    let mut profile = Profile::load()?;
    if profile.contacts.iter().any(|c| c.address == address) {
        return Err(ApiError::new(StatusCode::CONFLICT, "that address is already saved"));
    }
    if profile.contacts.iter().any(|c| c.name.eq_ignore_ascii_case(&name)) {
        return Err(ApiError::new(StatusCode::CONFLICT, "a contact with that name already exists"));
    }
    profile.contacts.push(Contact { name, address });
    profile.contacts.sort_by_key(|c| c.name.to_lowercase());
    profile.save()?;
    Ok(Json(json!({ "contacts": profile.contacts })))
}

async fn delete_contact(State(s): State<Shared>, UrlPath(address): UrlPath<String>) -> ApiResult {
    s.require_address()?;
    let address = normalize_address(&address);
    let _g = s.data_lock.lock().unwrap();
    let mut profile = Profile::load()?;
    let before = profile.contacts.len();
    profile.contacts.retain(|c| c.address != address);
    if profile.contacts.len() == before {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "contact not found"));
    }
    profile.save()?;
    Ok(Json(json!({ "contacts": profile.contacts })))
}

// ───────────────────────── settings ─────────────────────────

const MIN_AUTO_LOCK: u64 = 30;
const MAX_AUTO_LOCK: u64 = 3600;

async fn get_settings(State(s): State<Shared>) -> ApiResult {
    s.require_address()?;
    let _g = s.data_lock.lock().unwrap();
    let p = Profile::load()?;
    Ok(Json(json!({
        "auto_lock_secs": p.auto_lock_secs,
        "auto_lock_min": MIN_AUTO_LOCK,
        "auto_lock_max": MAX_AUTO_LOCK,
        "backup_confirmed": p.backup_confirmed,
    })))
}

#[derive(Deserialize)]
struct SettingsBody {
    auto_lock_secs: u64,
}

async fn set_settings(State(s): State<Shared>, Json(b): Json<SettingsBody>) -> ApiResult {
    s.require_address()?;
    if !(MIN_AUTO_LOCK..=MAX_AUTO_LOCK).contains(&b.auto_lock_secs) {
        return Err(bad(&format!(
            "auto-lock must be between {MIN_AUTO_LOCK} and {MAX_AUTO_LOCK} seconds"
        )));
    }
    let _g = s.data_lock.lock().unwrap();
    let mut p = Profile::load()?;
    p.auto_lock_secs = b.auto_lock_secs;
    p.save()?;
    s.auto_lock_secs.store(b.auto_lock_secs, Ordering::Relaxed);
    Ok(Json(json!({ "auto_lock_secs": b.auto_lock_secs })))
}

// ───────────────────────── activity alerts ─────────────────────────

/// Compare the current history with what we saw last time and record what is new.
/// The first scan after unlocking only sets the baseline, so old activity never alerts.
fn scan_events(s: &AppState) -> Result<(), String> {
    let Some(address) = s.address() else { return Ok(()) };
    let items = {
        let _g = s.data_lock.lock().unwrap();
        node::history(&address)?
    };

    let mut w = s.watch.lock().unwrap();
    if w.address.as_deref() != Some(address.as_str()) {
        w.address = Some(address);
        w.seen = items.iter().map(|i| (i.id.clone(), i.status.clone())).collect();
        w.events.clear();
        return Ok(());
    }

    for item in &items {
        let prev = w.seen.get(&item.id).cloned();
        if let Some((kind, message)) = describe(item, prev.as_deref()) {
            w.next_id += 1;
            let id = w.next_id;
            let counterparty = match item.kind.as_str() {
                "sent" => item.to.clone(),
                "received" => item.from.clone(),
                _ => None,
            };
            w.events.push(Event {
                id,
                kind: kind.into(),
                message,
                amount: item.amount,
                counterparty,
                block: item.block,
                timestamp: now_secs(),
            });
        }
        w.seen.insert(item.id.clone(), item.status.clone());
    }
    let excess = w.events.len().saturating_sub(200);
    w.events.drain(..excess);
    Ok(())
}

fn describe(item: &HistoryItem, prev: Option<&str>) -> Option<(&'static str, String)> {
    let confirmed = item.status == "confirmed";
    let amt = item.amount;
    let block = item.block.unwrap_or(0);
    let to = short(item.to.as_deref().unwrap_or(""));
    let from = short(item.from.as_deref().unwrap_or(""));
    match (item.kind.as_str(), prev, confirmed) {
        ("mined", None, _) => Some(("mined", format!("You mined block #{block} and earned {amt} coins"))),
        ("sent", None, false) => {
            Some(("sent_pending", format!("Sending {amt} to {to} (waiting to be mined)")))
        }
        ("sent", None, true) | ("sent", Some("pending"), true) => {
            Some(("sent_confirmed", format!("Sent {amt} to {to} (confirmed in block #{block})")))
        }
        ("received", None, false) => {
            Some(("received_pending", format!("Incoming {amt} from {from} (waiting to be mined)")))
        }
        ("received", None, true) | ("received", Some("pending"), true) => Some((
            "received_confirmed",
            format!("Received {amt} from {from} (confirmed in block #{block})"),
        )),
        _ => None,
    }
}

#[derive(Deserialize)]
struct EventsQuery {
    since: Option<u64>,
}

/// Poll this every few seconds. First call after unlocking returns no events and a `last_id`;
/// pass that back as `since` to receive only what happens afterwards.
async fn events(State(s): State<Shared>, Query(q): Query<EventsQuery>) -> ApiResult {
    s.require_address()?;
    scan_events(&s)?;
    let w = s.watch.lock().unwrap();
    let since = q.since.unwrap_or(0);
    let events: Vec<Event> = w.events.iter().filter(|e| e.id > since).cloned().collect();
    Ok(Json(json!({ "events": events, "last_id": w.next_id })))
}

// ───────────────────────── protection & server ─────────────────────────

/// Rejects requests whose Host or Origin isn't ours (blocks DNS-rebinding and cross-site POSTs),
/// and counts real user activity for the auto-lock timer.
async fn guard(State(s): State<Shared>, req: Request, next: Next) -> Response {
    let host_ok = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .map(|h| s.hosts.iter().any(|a| a == h))
        .unwrap_or(false);
    let origin_ok = match req.headers().get(header::ORIGIN) {
        None => true,
        Some(o) => o.to_str().map(|o| s.origins.iter().any(|a| a == o)).unwrap_or(false),
    };
    if !host_ok || !origin_ok {
        return ApiError::new(StatusCode::FORBIDDEN, "forbidden origin").into_response();
    }
    // Background polling must not keep the wallet unlocked forever
    if !matches!(req.uri().path(), "/api/status" | "/api/events" | "/api/rate") {
        s.touch();
    }
    next.run(req).await
}

pub async fn serve(port: u16) -> Result<(), String> {
    let profile = Profile::load().unwrap_or_default();
    let ui_port = 5173; // Vite's default dev-server port
    let mut hosts = vec![];
    let mut origins = vec![];
    for p in [port, ui_port] {
        for name in ["localhost", "127.0.0.1"] {
            hosts.push(format!("{name}:{p}"));
            origins.push(format!("http://{name}:{p}"));
        }
    }

    let state: Shared = Arc::new(AppState {
        session: Mutex::new(None),
        pending_2fa: Mutex::new(None),
        last_activity: Mutex::new(Instant::now()),
        auto_lock_secs: AtomicU64::new(profile.auto_lock_secs.clamp(MIN_AUTO_LOCK, MAX_AUTO_LOCK)),
        throttle: Mutex::new(Throttle::default()),
        used_codes: Mutex::new(vec![]),
        watch: Mutex::new(Watch::default()),
        data_lock: Mutex::new(()),
        hosts,
        origins: origins.clone(),
    });

    // Auto-lock: wipe the key from memory after a period of inactivity
    let timer_state = state.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let limit = timer_state.auto_lock_secs.load(Ordering::Relaxed);
            let idle = timer_state.last_activity.lock().unwrap().elapsed().as_secs();
            if idle >= limit && timer_state.address().is_some() {
                timer_state.lock_wallet();
                println!("Auto-locked after {limit}s of inactivity");
            }
        }
    });

    let cors = CorsLayer::new()
        .allow_origin(
            origins.iter().map(|o| o.parse::<HeaderValue>().unwrap()).collect::<Vec<_>>(),
        )
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE]);

    let mut app = Router::new()
        .route("/api/status", get(status))
        .route("/api/create", post(create))
        .route("/api/restore", post(restore))
        .route("/api/unlock", post(unlock))
        .route("/api/lock", post(lock))
        .route("/api/reveal-seed", post(reveal_seed))
        .route("/api/backup-confirmed", post(backup_confirmed))
        .route("/api/change-password", post(change_password))
        .route("/api/2fa/setup", post(twofa_setup))
        .route("/api/2fa/enable", post(twofa_enable))
        .route("/api/2fa/disable", post(twofa_disable))
        .route("/api/balance", get(balance))
        .route("/api/send", post(send))
        .route("/api/mine", post(mine))
        .route("/api/history", get(history))
        .route("/api/chain", get(get_chain))
        .route("/api/pending", get(get_pending))
        .route("/api/rate", get(get_rate))
        .route("/api/contacts", get(list_contacts).post(add_contact))
        .route("/api/contacts/:address", delete(delete_contact))
        .route("/api/settings", get(get_settings).post(set_settings))
        .route("/api/events", get(events));

    // If the React app has been built (frontend/dist), serve it from the same address
    if Path::new("frontend/dist/index.html").exists() {
        app = app.fallback_service(
            ServeDir::new("frontend/dist").fallback(ServeFile::new("frontend/dist/index.html")),
        );
        println!("Web UI: http://127.0.0.1:{port}");
    }

    let app = app
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .layer(cors) // outermost, so CORS preflights are answered before the guard
        .with_state(state);

    // 127.0.0.1 = this machine only; nobody else on your network can reach it
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| e.to_string())?;
    println!("API listening on http://127.0.0.1:{port}");
    axum::serve(listener, app).await.map_err(|e| e.to_string())
}
