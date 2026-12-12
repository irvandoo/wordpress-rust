//! API JSON publik (baca saja) dan dokumen OpenAPI.

use crate::{AppState, content, terms};
use crate::admin::can_manage;
use crate::auth::{self, CurrentUser};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::{Any, CorsLayer};

const PUBLISHED: &str = "status = 'published' AND published_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/posts", get(|s, q| list(s, q, "post")).post(|s, h, b| create(s, h, b, "post")))
        .route(
            "/api/v1/posts/{slug}",
            get(|s, p| one(s, p, "post")).put(|s, h, p, b| update(s, h, p, b, "post")).delete(|s, h, p| remove(s, h, p, "post")),
        )
        .route("/api/v1/pages", get(|s, q| list(s, q, "page")).post(|s, h, b| create(s, h, b, "page")))
        .route(
            "/api/v1/pages/{slug}",
            get(|s, p| one(s, p, "page")).put(|s, h, p, b| update(s, h, p, b, "page")).delete(|s, h, p| remove(s, h, p, "page")),
        )
        .route("/api/v1/categories", get(|s| term_list(s, "category")))
        .route("/api/v1/tags", get(|s| term_list(s, "tag")))
        .route("/api/v1/openapi.json", get(openapi))
        .layer(CorsLayer::new().allow_origin(Any).allow_methods([Method::GET]))
}

fn err(status: StatusCode, msg: &str) -> Response {
    (status, Json(json!({ "error": msg }))).into_response()
}

fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!("{e}");
    err(StatusCode::INTERNAL_SERVER_ERROR, "Terjadi kesalahan pada server.")
}

#[derive(Deserialize)]
pub struct Paging {
    page: Option<i64>,
    per_page: Option<i64>,
}

async fn list(State(state): State<AppState>, Query(p): Query<Paging>, kind: &'static str) -> Response {
    let per_page = p.per_page.unwrap_or(10).clamp(1, 50);
    let page = p.page.unwrap_or(1).clamp(1, 100_000);
    let total: i64 = match sqlx::query_scalar(&format!("SELECT count(*) FROM posts WHERE kind = ? AND {PUBLISHED}"))
        .bind(kind)
        .fetch_one(&state.pool)
        .await
    {
        Ok(n) => n,
        Err(e) => return internal(e),
    };
    let rows: Vec<(i64, String, String, String, String, String)> = match sqlx::query_as(&format!(
        "SELECT id, slug, title, published_at, updated_at, body_md FROM posts WHERE kind = ? AND {PUBLISHED}
         ORDER BY published_at DESC LIMIT ? OFFSET ?"
    ))
    .bind(kind)
    .bind(per_page)
    .bind((page - 1) * per_page)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return internal(e),
    };
    let mut items = Vec::new();
    for (id, slug, title, published, updated, md) in rows {
        items.push(summary(&state, id, &slug, &title, &published, &updated, &content::excerpt(&md, 200), kind).await);
    }
    Json(json!({ "items": items, "page": page, "per_page": per_page, "total": total })).into_response()
}

#[allow(clippy::too_many_arguments)]
async fn summary(state: &AppState, id: i64, slug: &str, title: &str, published: &str, updated: &str, excerpt: &str, kind: &str) -> Value {
    let mut v = json!({
        "id": id, "slug": slug, "title": title, "excerpt": excerpt,
        "url": format!("{}/{slug}", state.site_url), "published_at": published, "updated_at": updated,
    });
    if kind == "post" {
        let pick = |t: Vec<(String, String)>| t.into_iter().map(|(name, slug)| json!({"name": name, "slug": slug})).collect::<Vec<_>>();
        v["categories"] = json!(pick(terms::terms_for(&state.pool, id, "category").await));
        v["tags"] = json!(pick(terms::terms_for(&state.pool, id, "tag").await));
    }
    v
}

async fn one(State(state): State<AppState>, Path(slug): Path<String>, kind: &'static str) -> Response {
    let row: Option<(i64, String, String, String, String, String)> = match sqlx::query_as(&format!(
        "SELECT id, title, published_at, updated_at, body_md, body_html FROM posts
         WHERE kind = ? AND slug = ? AND {PUBLISHED}"
    ))
    .bind(kind)
    .bind(&slug)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return internal(e),
    };
    let Some((id, title, published, updated, md, body_html)) = row else {
        return err(StatusCode::NOT_FOUND, "Tidak ditemukan.");
    };
    let mut v = summary(&state, id, &slug, &title, &published, &updated, &content::excerpt(&md, 200), kind).await;
    v["content_markdown"] = json!(md);
    v["content_html"] = json!(body_html);
    Json(v).into_response()
}

async fn term_list(State(state): State<AppState>, taxonomy: &'static str) -> Response {
    let rows: Vec<(String, String, i64)> = match sqlx::query_as(&format!(
        "SELECT t.name, t.slug, count(p.id) FROM terms t
         JOIN post_terms pt ON pt.term_id = t.id
         JOIN posts p ON p.id = pt.post_id AND p.kind = 'post' AND p.{PUBLISHED}
         WHERE t.taxonomy = ? GROUP BY t.id ORDER BY t.name LIMIT 500"
    ))
    .bind(taxonomy)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return internal(e),
    };
    Json(json!({ "items": rows.into_iter().map(|(name, slug, count)| json!({"name": name, "slug": slug, "count": count})).collect::<Vec<_>>() }))
        .into_response()
}

async fn openapi(State(state): State<AppState>) -> Json<Value> {
    let paging = json!([
        {"name": "page", "in": "query", "schema": {"type": "integer", "minimum": 1, "default": 1}},
        {"name": "per_page", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 50, "default": 10}}
    ]);
    let slug = json!([{"name": "slug", "in": "path", "required": true, "schema": {"type": "string"}}]);
    let ok = json!({"200": {"description": "Berhasil"}});
    let ok_nf = json!({"200": {"description": "Berhasil"}, "404": {"description": "Tidak ditemukan"}});
    Json(json!({
        "openapi": "3.0.3",
        "info": {"title": "CMS Rust API", "version": "1.1.0", "description": "GET publik untuk konten terbit; POST/PUT/DELETE memakai token Bearer dari /admin/tokens."},
        "components": {"securitySchemes": {"bearer": {"type": "http", "scheme": "bearer"}}},
        "servers": [{"url": state.site_url}],
        "paths": {
            "/api/v1/posts": {"get": {"summary": "Daftar post", "parameters": paging, "responses": ok}, "post": {"summary": "Buat post (Bearer)", "security": [{"bearer": []}], "responses": {"201": {"description": "Dibuat"}, "401": {"description": "Token tidak valid"}}}},
            "/api/v1/posts/{slug}": {"get": {"summary": "Detail post", "parameters": slug, "responses": ok_nf}, "put": {"summary": "Ubah post berdasarkan id (Bearer)", "security": [{"bearer": []}], "responses": ok_nf}, "delete": {"summary": "Hapus post berdasarkan id (Bearer)", "security": [{"bearer": []}], "responses": {"204": {"description": "Dihapus"}}}},
            "/api/v1/pages": {"get": {"summary": "Daftar halaman", "parameters": paging, "responses": ok}},
            "/api/v1/pages/{slug}": {"get": {"summary": "Detail halaman", "parameters": slug, "responses": ok_nf}},
            "/api/v1/categories": {"get": {"summary": "Daftar kategori", "responses": ok}},
            "/api/v1/tags": {"get": {"summary": "Daftar tag", "responses": ok}}
        }
    }))
}

// ---------- tulis (token Bearer) ----------

#[derive(Deserialize)]
pub struct Input {
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    content_markdown: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
}

async fn bearer(state: &AppState, headers: &HeaderMap) -> Result<CurrentUser, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or_default();
    if token.is_empty() {
        return Err(err(StatusCode::UNAUTHORIZED, "Token Bearer diperlukan."));
    }
    auth::user_for_api_token(&state.pool, token)
        .await
        .ok_or_else(|| err(StatusCode::UNAUTHORIZED, "Token tidak valid."))
}

fn check(i: &Input) -> Result<(), Response> {
    let t = i.title.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "Judul wajib diisi (maks. 200 karakter)."));
    }
    if i.slug.chars().count() > 120 || i.content_markdown.len() > 500_000 {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "Slug atau isi terlalu panjang."));
    }
    if !matches!(i.status.as_str(), "" | "draft" | "published") {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "status harus draft atau published."));
    }
    Ok(())
}

async fn set_terms(state: &AppState, id: i64, i: &Input) -> Result<(), sqlx::Error> {
    terms::set_terms(&state.pool, id, "category", &terms::parse_names(&i.categories.join(","))).await?;
    terms::set_terms(&state.pool, id, "tag", &terms::parse_names(&i.tags.join(","))).await
}

async fn create(State(state): State<AppState>, headers: HeaderMap, Json(i): Json<Input>, kind: &'static str) -> Response {
    let user = match bearer(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    if !can_manage(&user, kind, None) {
        return err(StatusCode::FORBIDDEN, "Anda tidak punya izin.");
    }
    if let Err(r) = check(&i) {
        return r;
    }
    let wanted = if i.slug.trim().is_empty() { i.title.as_str() } else { i.slug.as_str() };
    let slug = match content::unique_slug(&state.pool, kind, wanted, None).await {
        Ok(s) => s,
        Err(e) => return internal(e),
    };
    let published = i.status == "published";
    let res = sqlx::query(
        "INSERT INTO posts (kind, status, slug, title, body_md, body_html, author_id, published_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, CASE WHEN ? THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)",
    )
    .bind(kind)
    .bind(if published { "published" } else { "draft" })
    .bind(&slug)
    .bind(i.title.trim())
    .bind(&i.content_markdown)
    .bind(content::render_markdown(&i.content_markdown))
    .bind(user.id)
    .bind(published)
    .execute(&state.pool)
    .await;
    let id = match res {
        Ok(r) => r.last_insert_rowid(),
        Err(e) => return internal(e),
    };
    if kind == "post" {
        if let Err(e) = set_terms(&state, id, &i).await {
            return internal(e);
        }
    }
    (StatusCode::CREATED, Json(json!({ "id": id, "slug": slug, "url": format!("{}/{slug}", state.site_url) }))).into_response()
}

async fn owned(state: &AppState, user: &CurrentUser, kind: &str, id: i64) -> Result<(String, String), Response> {
    let row: Option<(i64, String, String)> = sqlx::query_as("SELECT author_id, slug, status FROM posts WHERE id = ? AND kind = ?")
        .bind(id)
        .bind(kind)
        .fetch_optional(&state.pool)
        .await
        .map_err(internal)?;
    let Some((author, slug, status)) = row else { return Err(err(StatusCode::NOT_FOUND, "Tidak ditemukan.")) };
    if !can_manage(user, kind, Some(author)) {
        return Err(err(StatusCode::FORBIDDEN, "Anda tidak punya izin."));
    }
    Ok((slug, status))
}

async fn update(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<i64>, Json(i): Json<Input>, kind: &'static str) -> Response {
    let user = match bearer(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let (old_slug, old_status) = match owned(&state, &user, kind, id).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    if let Err(r) = check(&i) {
        return r;
    }
    let wanted = if i.slug.trim().is_empty() { i.title.as_str() } else { i.slug.as_str() };
    let slug = match content::unique_slug(&state.pool, kind, wanted, Some(id)).await {
        Ok(s) => s,
        Err(e) => return internal(e),
    };
    let published = i.status == "published";
    if old_status == "published" && old_slug != slug {
        let _ = sqlx::query("INSERT OR REPLACE INTO redirects (from_path, to_path, status) VALUES (?, ?, 301)")
            .bind(format!("/{old_slug}"))
            .bind(format!("/{slug}"))
            .execute(&state.pool)
            .await;
    }
    let res = sqlx::query(
        "UPDATE posts SET status = ?, slug = ?, title = ?, body_md = ?, body_html = ?,
           published_at = CASE WHEN ? THEN COALESCE(published_at, strftime('%Y-%m-%dT%H:%M:%fZ','now')) ELSE published_at END,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ? AND kind = ?",
    )
    .bind(if published { "published" } else { "draft" })
    .bind(&slug)
    .bind(i.title.trim())
    .bind(&i.content_markdown)
    .bind(content::render_markdown(&i.content_markdown))
    .bind(published)
    .bind(id)
    .bind(kind)
    .execute(&state.pool)
    .await;
    if let Err(e) = res {
        return internal(e);
    }
    if kind == "post" {
        if let Err(e) = set_terms(&state, id, &i).await {
            return internal(e);
        }
    }
    Json(json!({ "id": id, "slug": slug, "url": format!("{}/{slug}", state.site_url) })).into_response()
}

async fn remove(State(state): State<AppState>, headers: HeaderMap, Path(id): Path<i64>, kind: &'static str) -> Response {
    let user = match bearer(&state, &headers).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    if let Err(r) = owned(&state, &user, kind, id).await {
        return r;
    }
    match sqlx::query("DELETE FROM posts WHERE id = ? AND kind = ?").bind(id).bind(kind).execute(&state.pool).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal(e),
    }
}
