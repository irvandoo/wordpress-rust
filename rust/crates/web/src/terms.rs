//! Kategori dan tag.

use crate::content::slugify;
use sqlx::SqlitePool;

/// Memecah "a, b, c" menjadi nama unik (maks. 20 nama, 50 karakter).
pub fn parse_names(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in s.split(',') {
        let name: String = raw.trim().chars().take(50).collect();
        if name.is_empty() || slugify(&name).is_empty() {
            continue;
        }
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            out.push(name);
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

/// Mengganti seluruh term (satu taksonomi) milik sebuah post.
pub async fn set_terms(pool: &SqlitePool, post_id: i64, taxonomy: &str, names: &[String]) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM post_terms WHERE post_id = ? AND term_id IN (SELECT id FROM terms WHERE taxonomy = ?)")
        .bind(post_id)
        .bind(taxonomy)
        .execute(&mut *tx)
        .await?;
    for name in names {
        let slug = slugify(name);
        sqlx::query("INSERT OR IGNORE INTO terms (taxonomy, slug, name) VALUES (?, ?, ?)")
            .bind(taxonomy)
            .bind(&slug)
            .bind(name)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO post_terms (post_id, term_id)
             SELECT ?, id FROM terms WHERE taxonomy = ? AND slug = ?",
        )
        .bind(post_id)
        .bind(taxonomy)
        .bind(&slug)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// (nama, slug) term milik post.
pub async fn terms_for(pool: &SqlitePool, post_id: i64, taxonomy: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT t.name, t.slug FROM terms t JOIN post_terms pt ON pt.term_id = t.id
         WHERE pt.post_id = ? AND t.taxonomy = ? ORDER BY t.name",
    )
    .bind(post_id)
    .bind(taxonomy)
    .fetch_all(pool)
    .await
    .unwrap_or_default()
}

pub async fn names_csv(pool: &SqlitePool, post_id: i64, taxonomy: &str) -> String {
    terms_for(pool, post_id, taxonomy).await.into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unique_names() {
        assert_eq!(parse_names(" Rust, rust ,  Web ,, !!! "), vec!["Rust", "Web"]);
    }

    #[tokio::test]
    async fn set_and_read_terms() {
        let pool = db::connect("sqlite::memory:").await.unwrap();
        sqlx::query("INSERT INTO users (login,email,password_hash,role) VALUES ('a','a@b.c','x','admin')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO posts (slug,title,author_id) VALUES ('p','P',1)").execute(&pool).await.unwrap();
        set_terms(&pool, 1, "tag", &["Rust".into(), "Web Dev".into()]).await.unwrap();
        set_terms(&pool, 1, "category", &["Berita".into()]).await.unwrap();
        assert_eq!(names_csv(&pool, 1, "tag").await, "Rust, Web Dev");
        set_terms(&pool, 1, "tag", &["Rust".into()]).await.unwrap();
        assert_eq!(names_csv(&pool, 1, "tag").await, "Rust");
        assert_eq!(names_csv(&pool, 1, "category").await, "Berita");
    }
}
