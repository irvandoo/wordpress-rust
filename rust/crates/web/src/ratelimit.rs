//! Pembatas kecepatan jendela-tetap (dalam memori) dan penentuan IP klien.

use crate::AppState;
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_KEYS: usize = 100_000;

#[derive(Default)]
pub struct RateLimiter(Mutex<HashMap<String, (u32, Instant)>>);

impl RateLimiter {
    /// Mencatat satu kejadian. `Err(detik)` bila batas `max` per `window` terlampaui.
    pub fn hit(&self, key: &str, max: u32, window: Duration) -> Result<(), u64> {
        let mut map = self.0.lock().unwrap();
        if map.len() >= MAX_KEYS {
            map.retain(|_, (_, start)| start.elapsed() < window);
            if map.len() >= MAX_KEYS {
                map.clear();
            }
        }
        let entry = map.entry(key.to_string()).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= window {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
        if entry.0 > max {
            Err(window.saturating_sub(entry.1.elapsed()).as_secs().max(1))
        } else {
            Ok(())
        }
    }

    /// Membuang entri yang jendelanya sudah lewat.
    pub fn prune(&self, window: Duration) {
        self.0.lock().unwrap().retain(|_, (_, start)| start.elapsed() < window);
    }
}

/// Alamat IP klien yang dipakai untuk pembatasan.
#[derive(Clone, Debug)]
pub struct ClientIp(pub String);

/// Menentukan IP klien. Header `X-Forwarded-For` hanya dipercaya bila `TRUST_PROXY` aktif;
/// entri paling kanan dipakai karena ditambahkan oleh proxy tepercaya (asumsi satu proxy).
pub async fn client_ip(State(state): State<AppState>, mut req: Request, next: Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip().to_string())
        .unwrap_or_else(|| "127.0.0.1".into());
    let ip = if state.trust_proxy {
        req.headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.len() <= 45)
            .unwrap_or(peer)
    } else {
        peer
    };
    req.extensions_mut().insert(ClientIp(ip));
    next.run(req).await
}

pub fn too_many(retry: u64) -> Response {
    let mut res = (StatusCode::TOO_MANY_REQUESTS, "Terlalu banyak permintaan. Coba lagi nanti.").into_response();
    if let Ok(v) = HeaderValue::from_str(&retry.to_string()) {
        res.headers_mut().insert(header::RETRY_AFTER, v);
    }
    res
}

/// Pembatas untuk /api/*: tulis 60/menit, baca 300/menit per IP.
pub async fn api_limit(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let ip = req.extensions().get::<ClientIp>().map(|c| c.0.clone()).unwrap_or_default();
    let write = !matches!(req.method(), &axum::http::Method::GET | &axum::http::Method::HEAD | &axum::http::Method::OPTIONS);
    let (key, max) = if write { (format!("api-w:{ip}"), 60) } else { (format!("api-r:{ip}"), 300) };
    match state.rl.hit(&key, max, Duration::from_secs(60)) {
        Ok(()) => next.run(req).await,
        Err(retry) => too_many(retry),
    }
}

/// Kata sandi terlalu umum atau lemah untuk dipakai (sudah diketahui panjang >= 12).
pub fn weak_password(pw: &str) -> bool {
    const COMMON: &[&str] = &[
        "password", "passw0rd", "qwerty", "123456", "abcdef", "letmein", "iloveyou", "admin123", "welcome",
        "rahasia123", "indonesia123",
    ];
    let lower = pw.to_lowercase();
    // Sandi berisi kata umum hanya dianggap lemah bila variasi karakternya rendah.
    let uniq = lower.chars().collect::<std::collections::HashSet<_>>().len();
    uniq < 5 || (COMMON.iter().any(|c| lower.contains(c)) && uniq <= 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_blocks_then_resets() {
        let rl = RateLimiter::default();
        for _ in 0..3 {
            assert!(rl.hit("k", 3, Duration::from_millis(60)).is_ok());
        }
        assert!(rl.hit("k", 3, Duration::from_millis(60)).is_err());
        assert!(rl.hit("lain", 3, Duration::from_millis(60)).is_ok());
        std::thread::sleep(Duration::from_millis(70));
        assert!(rl.hit("k", 3, Duration::from_millis(60)).is_ok());
    }

    #[test]
    fn weak_passwords() {
        assert!(weak_password("aaaaaaaaaaaaaa"));
        assert!(weak_password("passwordpassword"));
        assert!(weak_password("123456789012"));
        assert!(!weak_password("kata-sandi-panjang"));
        assert!(!weak_password("kuda-biru-melompat-7"));
    }
}
