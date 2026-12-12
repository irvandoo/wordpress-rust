//! API JSON publik (baca saja) dan dokumen OpenAPI.

use crate::{AppState, content, terms};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::{Any, CorsLayer};

const PUBLISHED: &str = "status = 'published' AND published_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/posts", get(|s, q| list(s, q, "post")))
        .route("/api/v1/posts/{slug}", get(|s, p| one(s, p, "post")))
        .route("/api/v1/pages", get(|s, q| list(s, q, "page")))
        .route("/api/v1/pages/{slug}", get(|s, p| one(s, p, "page")))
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
        "info": {"title": "CMS Rust API", "version": "1.0.0", "description": "API publik baca-saja untuk konten yang sudah terbit."},
        "servers": [{"url": state.site_url}],
        "paths": {
            "/api/v1/posts": {"get": {"summary": "Daftar post", "parameters": paging, "responses": ok}},
            "/api/v1/posts/{slug}": {"get": {"summary": "Detail post", "parameters": slug, "responses": ok_nf}},
            "/api/v1/pages": {"get": {"summary": "Daftar halaman", "parameters": paging, "responses": ok}},
            "/api/v1/pages/{slug}": {"get": {"summary": "Detail halaman", "parameters": slug, "responses": ok_nf}},
            "/api/v1/categories": {"get": {"summary": "Daftar kategori", "responses": ok}},
            "/api/v1/tags": {"get": {"summary": "Daftar tag", "responses": ok}}
        }
    }))
}
