//! A SIMULATED price for the coin. There is no real market behind it:
//! it is a deterministic wave function of the clock, so it moves believably
//! and every request at the same moment sees the same number.

use serde_json::{json, Value};
use std::f64::consts::TAU;

use crate::util::now_secs;

pub const CURRENCY: &str = "USD";

pub fn price_at(ts: u64) -> f64 {
    let t = ts as f64;
    let slow = 0.30 * (TAU * t / 604_800.0).sin(); // 1-week swing
    let medium = 0.10 * (TAU * t / 43_200.0 + 1.3).sin(); // 12-hour swing
    let fast = 0.04 * (TAU * t / 2_820.0 + 0.4).sin(); // 47-minute wiggle
    // pseudo-random jitter that changes every 5 minutes
    let bucket = ts / 300;
    let h = bucket.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17) % 1000;
    let jitter = (h as f64 / 1000.0 - 0.5) * 0.03;
    let price = 2.50 + slow + medium + fast + jitter;
    (price * 10_000.0).round() / 10_000.0
}

pub fn price_now() -> f64 {
    price_at(now_secs())
}

pub fn snapshot() -> Value {
    let now = now_secs();
    let price = price_at(now);
    let day_ago = price_at(now.saturating_sub(86_400));
    let history: Vec<Value> = (0..=48)
        .map(|i| {
            let t = now.saturating_sub((48 - i) * 1_800);
            json!({ "t": t, "price": price_at(t) })
        })
        .collect();
    json!({
        "currency": CURRENCY,
        "simulated": true,
        "price": price,
        "change_24h_pct": ((price - day_ago) / day_ago * 10_000.0).round() / 100.0,
        "history": history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_is_sane_and_deterministic() {
        for t in (0..10_000_000u64).step_by(7_919) {
            let p = price_at(t);
            assert!(p > 1.0 && p < 4.5, "price {p} out of range at {t}");
            assert_eq!(p, price_at(t));
        }
    }
}
