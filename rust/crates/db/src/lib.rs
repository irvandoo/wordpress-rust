//! Lapisan database: koneksi SQLite (mode WAL) dan migrasi.

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use std::str::FromStr;

pub use sqlx::SqlitePool;

/// Membuka pool SQLite, mengaktifkan WAL dan foreign key, lalu menjalankan migrasi.
pub async fn connect(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let in_memory = url.contains(":memory:");
    let mut options = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .foreign_keys(true);
    if !in_memory {
        options = options.journal_mode(SqliteJournalMode::Wal).synchronous(SqliteSynchronous::Normal);
    }
    // Basis data memori hanya hidup per koneksi, jadi pool dibatasi satu koneksi.
    let max = if in_memory { 1 } else { 8 };
    let pool = SqlitePoolOptions::new().max_connections(max).connect_with(options).await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn migrates_in_memory() {
        let pool = super::connect("sqlite::memory:").await.unwrap();
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('users','sessions','posts','redirects')",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(n, 4);
    }
}
