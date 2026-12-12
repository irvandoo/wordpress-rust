//! Hash kata sandi, sesi, token CSRF, dan pembatasan percobaan login.

use rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const SESSION_COOKIE: &str = "cms_session";
pub const CSRF_COOKIE: &str = "cms_csrf";
pub const SESSION_TTL_SECS: i64 = 14 * 24 * 3600;

const MAX_ATTEMPTS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(15 * 60);

/// Token acak 256-bit dalam heksadesimal.
pub fn random_token() -> String {
    let mut buf = [0u8; 32];
    OsRng.fill_bytes(&mut buf);
    hex(&buf)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Perbandingan waktu-konstan untuk token CSRF.
pub fn constant_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub async fn hash_password(password: String) -> anyhow::Result<String> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|h| h.to_string())
            .map_err(|e| anyhow::anyhow!("hash gagal: {e}"))
    })
    .await?
}

/// Memverifikasi kata sandi. `hash = None` tetap menjalankan hashing agar waktu respons
/// tidak membocorkan apakah pengguna ada.
pub async fn verify_password(password: String, hash: Option<String>) -> bool {
    tokio::task::spawn_blocking(move || {
        let stored = hash.clone().unwrap_or_else(|| DUMMY_HASH.to_string());
        let Ok(parsed) = PasswordHash::new(&stored) else { return false };
        let ok = Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok();
        ok && hash.is_some()
    })
    .await
    .unwrap_or(false)
}

// Hash Argon2id valid (kata sandi tidak dipakai di mana pun), hanya untuk menyamakan waktu.
const DUMMY_HASH: &str =
    "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$7hSQk4X4X2m9kQ3vJ0m3n1Qy9Zl8bq6dC9n4oT1uY2w";

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub async fn create_session(pool: &SqlitePool, user_id: i64) -> Result<String, sqlx::Error> {
    let token = random_token();
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(token_hash(&token))
        .bind(user_id)
        .bind(now() + SESSION_TTL_SECS)
        .execute(pool)
        .await?;
    Ok(token)
}

pub async fn delete_session(pool: &SqlitePool, token: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(token_hash(token))
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: i64,
    pub login: String,
    pub role: String,
}

pub async fn user_for_session(pool: &SqlitePool, token: &str) -> Option<CurrentUser> {
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT u.id, u.login, u.role FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > ?",
    )
    .bind(token_hash(token))
    .bind(now())
    .fetch_optional(pool)
    .await
    .ok()?;
    row.map(|(id, login, role)| CurrentUser { id, login, role })
}

/// Pengguna pemilik token API (`Authorization: Bearer cms_...`).
pub async fn user_for_api_token(pool: &SqlitePool, token: &str) -> Option<CurrentUser> {
    let hash = token_hash(token);
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT u.id, u.login, u.role FROM api_tokens a JOIN users u ON u.id = a.user_id WHERE a.token_hash = ?",
    )
    .bind(&hash)
    .fetch_optional(pool)
    .await
    .ok()?;
    let _ = sqlx::query("UPDATE api_tokens SET last_used = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE token_hash = ?")
        .bind(&hash)
        .execute(pool)
        .await;
    row.map(|(id, login, role)| CurrentUser { id, login, role })
}

/// Pembatas percobaan login per nama pengguna (dalam memori).
#[derive(Default)]
pub struct LoginLimiter(Mutex<HashMap<String, (u32, Instant)>>);

impl LoginLimiter {
    pub fn is_locked(&self, key: &str) -> bool {
        let mut map = self.0.lock().unwrap();
        match map.get(key) {
            Some((n, since)) if *n >= MAX_ATTEMPTS => {
                if since.elapsed() < LOCKOUT {
                    true
                } else {
                    map.remove(key);
                    false
                }
            }
            _ => false,
        }
    }

    pub fn record_failure(&self, key: &str) {
        let mut map = self.0.lock().unwrap();
        let entry = map.entry(key.to_string()).or_insert((0, Instant::now()));
        if entry.1.elapsed() >= LOCKOUT {
            *entry = (0, Instant::now());
        }
        entry.0 += 1;
        entry.1 = Instant::now();
    }

    pub fn reset(&self, key: &str) {
        self.0.lock().unwrap().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn hash_roundtrip_and_dummy_parses() {
        assert!(PasswordHash::new(DUMMY_HASH).is_ok(), "DUMMY_HASH harus valid agar waktu respons seragam");
        let h = hash_password("kata-sandi-panjang".into()).await.unwrap();
        assert!(verify_password("kata-sandi-panjang".into(), Some(h.clone())).await);
        assert!(!verify_password("salah".into(), Some(h)).await);
        assert!(!verify_password("apa-saja".into(), None).await);
    }
}
