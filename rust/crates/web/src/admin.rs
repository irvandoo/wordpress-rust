//! Manajemen konten di dasbor: daftar, buat, ubah, hapus untuk post dan halaman.

use crate::auth::CurrentUser;
use crate::pages::{csrf_ok, current_user, html, issue_csrf, server_error};
use crate::{AppState, content, terms};
use askama::Template;
use axum::{
    Form,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;

struct Row {
    id: i64,
    title: String,
    slug: String,
    status: String,
    date: String,
}

#[derive(Template)]
#[template(path = "admin_list.html")]
struct ListPage<'a> {
    csrf: &'a str,
    kind_path: &'a str,
    heading: &'a str,
    rows: Vec<Row>,
}

#[derive(Template)]
#[template(path = "admin_edit.html")]
struct EditPage<'a> {
    csrf: &'a str,
    kind_path: &'a str,
    heading: &'a str,
    action: String,
    error: Option<&'a str>,
    title: &'a str,
    slug: &'a str,
    body_md: &'a str,
    categories: &'a str,
    tags: &'a str,
    show_terms: bool,
    published: bool,
    can_delete: bool,
    id: i64,
}

fn kind_of(path: &str) -> Option<(&'static str, &'static str)> {
    match path {
        "posts" => Some(("post", "Post")),
        "pages" => Some(("page", "Halaman")),
        _ => None,
    }
}

/// Aturan akses: halaman hanya editor/admin; author hanya mengelola post miliknya.
pub(crate) fn can_manage(user: &CurrentUser, kind: &str, author_id: Option<i64>) -> bool {
    match user.role.as_str() {
        "admin" | "editor" => true,
        "author" => kind == "post" && author_id.is_none_or(|a| a == user.id),
        _ => false,
    }
}

fn forbidden() -> Response {
    (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response()
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Tidak ditemukan.").into_response()
}

async fn guard(state: &AppState, jar: &CookieJar) -> Result<CurrentUser, Response> {
    current_user(state, jar).await.ok_or_else(|| Redirect::to("/login").into_response())
}

pub async fn list(State(state): State<AppState>, jar: CookieJar, Path(kind_path): Path<String>) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, label)) = kind_of(&kind_path) else { return not_found() };
    if !can_manage(&user, kind, None) {
        return forbidden();
    }
    let only_own = user.role == "author";
    let rows: Vec<(i64, String, String, String, Option<String>)> = match sqlx::query_as(
        "SELECT id, title, slug, status, published_at FROM posts
         WHERE kind = ? AND (? = 0 OR author_id = ?) ORDER BY updated_at DESC LIMIT 200",
    )
    .bind(kind)
    .bind(only_own as i64)
    .bind(user.id)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let rows = rows
        .into_iter()
        .map(|(id, title, slug, status, date)| Row {
            id,
            title,
            slug,
            status,
            date: date.map(|d| d.chars().take(10).collect()).unwrap_or_default(),
        })
        .collect();
    let (jar, csrf) = issue_csrf(&state, jar);
    let heading = format!("{label}");
    (jar, html(ListPage { csrf: &csrf, kind_path: &kind_path, heading: &heading, rows })).into_response()
}

pub async fn new_get(State(state): State<AppState>, jar: CookieJar, Path(kind_path): Path<String>) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, label)) = kind_of(&kind_path) else { return not_found() };
    if !can_manage(&user, kind, None) {
        return forbidden();
    }
    let (jar, csrf) = issue_csrf(&state, jar);
    let page = EditPage {
        csrf: &csrf,
        kind_path: &kind_path,
        heading: &format!("{label} baru"),
        action: format!("/admin/{kind_path}/new"),
        error: None,
        title: "",
        slug: "",
        body_md: "",
        categories: "",
        tags: "",
        show_terms: kind == "post",
        published: false,
        can_delete: false,
        id: 0,
    };
    (jar, html(page)).into_response()
}

#[derive(Deserialize)]
pub struct ContentForm {
    csrf: String,
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    body_md: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    categories: String,
    #[serde(default)]
    tags: String,
}

fn validate(f: &ContentForm) -> Result<(), &'static str> {
    let t = f.title.trim();
    if t.is_empty() || t.chars().count() > 200 {
        return Err("Judul wajib diisi (maks. 200 karakter).");
    }
    if f.slug.chars().count() > 120 {
        return Err("Slug terlalu panjang.");
    }
    if f.body_md.len() > 500_000 {
        return Err("Isi terlalu panjang.");
    }
    Ok(())
}

fn rerender(state: &AppState, jar: CookieJar, kind_path: &str, label: &str, action: String, id: i64, f: &ContentForm, msg: &str) -> Response {
    let (jar, csrf) = issue_csrf(state, jar);
    let page = EditPage {
        csrf: &csrf,
        kind_path,
        heading: label,
        action,
        error: Some(msg),
        title: &f.title,
        slug: &f.slug,
        body_md: &f.body_md,
        categories: &f.categories,
        tags: &f.tags,
        show_terms: kind_path == "posts",
        published: f.status == "published",
        can_delete: id != 0,
        id,
    };
    (StatusCode::UNPROCESSABLE_ENTITY, jar, html(page)).into_response()
}

pub async fn new_post(
    State(state): State<AppState>,
    jar: CookieJar,
    Path(kind_path): Path<String>,
    Form(f): Form<ContentForm>,
) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, label)) = kind_of(&kind_path) else { return not_found() };
    if !can_manage(&user, kind, None) {
        return forbidden();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    if let Err(m) = validate(&f) {
        return rerender(&state, jar, &kind_path, label, format!("/admin/{kind_path}/new"), 0, &f, m);
    }
    let wanted = if f.slug.trim().is_empty() { f.title.as_str() } else { f.slug.as_str() };
    let slug = match content::unique_slug(&state.pool, kind, wanted, None).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let published = f.status == "published";
    let res = sqlx::query(
        "INSERT INTO posts (kind, status, slug, title, body_md, body_html, author_id, published_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, CASE WHEN ? THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END)",
    )
    .bind(kind)
    .bind(if published { "published" } else { "draft" })
    .bind(&slug)
    .bind(f.title.trim())
    .bind(&f.body_md)
    .bind(content::render_markdown(&f.body_md))
    .bind(user.id)
    .bind(published)
    .execute(&state.pool)
    .await;
    match res {
        Ok(done) => {
            if kind == "post" {
                if let Err(e) = save_terms(&state, done.last_insert_rowid(), &f).await {
                    return server_error(e);
                }
            }
            Redirect::to(&format!("/admin/{kind_path}")).into_response()
        }
        Err(e) => server_error(e),
    }
}

async fn save_terms(state: &AppState, id: i64, f: &ContentForm) -> Result<(), sqlx::Error> {
    terms::set_terms(&state.pool, id, "category", &terms::parse_names(&f.categories)).await?;
    terms::set_terms(&state.pool, id, "tag", &terms::parse_names(&f.tags)).await
}

async fn load(state: &AppState, kind: &str, id: i64) -> Result<Option<(i64, String, String, String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT author_id, title, slug, body_md, status FROM posts WHERE id = ? AND kind = ?")
        .bind(id)
        .bind(kind)
        .fetch_optional(&state.pool)
        .await
}

pub async fn edit_get(State(state): State<AppState>, jar: CookieJar, Path((kind_path, id)): Path<(String, i64)>) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, label)) = kind_of(&kind_path) else { return not_found() };
    let row = match load(&state, kind, id).await {
        Ok(Some(r)) => r,
        Ok(None) => return not_found(),
        Err(e) => return server_error(e),
    };
    if !can_manage(&user, kind, Some(row.0)) {
        return forbidden();
    }
    let cats = terms::names_csv(&state.pool, id, "category").await;
    let tags = terms::names_csv(&state.pool, id, "tag").await;
    let (jar, csrf) = issue_csrf(&state, jar);
    let page = EditPage {
        csrf: &csrf,
        kind_path: &kind_path,
        heading: &format!("Ubah {}", label.to_lowercase()),
        action: format!("/admin/{kind_path}/{id}"),
        error: None,
        title: &row.1,
        slug: &row.2,
        body_md: &row.3,
        categories: &cats,
        tags: &tags,
        show_terms: kind == "post",
        published: row.4 == "published",
        can_delete: true,
        id,
    };
    (jar, html(page)).into_response()
}

pub async fn edit_post(
    State(state): State<AppState>,
    jar: CookieJar,
    Path((kind_path, id)): Path<(String, i64)>,
    Form(f): Form<ContentForm>,
) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, label)) = kind_of(&kind_path) else { return not_found() };
    let row = match load(&state, kind, id).await {
        Ok(Some(r)) => r,
        Ok(None) => return not_found(),
        Err(e) => return server_error(e),
    };
    if !can_manage(&user, kind, Some(row.0)) {
        return forbidden();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    if let Err(m) = validate(&f) {
        return rerender(&state, jar, &kind_path, label, format!("/admin/{kind_path}/{id}"), id, &f, m);
    }
    let wanted = if f.slug.trim().is_empty() { f.title.as_str() } else { f.slug.as_str() };
    let slug = match content::unique_slug(&state.pool, kind, wanted, Some(id)).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let published = f.status == "published";
    // Slug lama yang sudah terbit dialihkan 301 agar tautan lama tidak putus.
    if row.4 == "published" && row.2 != slug {
        let _ = sqlx::query("INSERT OR REPLACE INTO redirects (from_path, to_path, status) VALUES (?, ?, 301)")
            .bind(format!("/{}", row.2))
            .bind(format!("/{slug}"))
            .execute(&state.pool)
            .await;
    }
    let res = sqlx::query(
        "UPDATE posts SET status = ?, slug = ?, title = ?, body_md = ?, body_html = ?,
           published_at = CASE WHEN ? THEN COALESCE(published_at, strftime('%Y-%m-%dT%H:%M:%fZ','now')) ELSE published_at END,
           updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')
         WHERE id = ? AND kind = ?",
    )
    .bind(if published { "published" } else { "draft" })
    .bind(&slug)
    .bind(f.title.trim())
    .bind(&f.body_md)
    .bind(content::render_markdown(&f.body_md))
    .bind(published)
    .bind(id)
    .bind(kind)
    .execute(&state.pool)
    .await;
    match res {
        Ok(_) => {
            if kind == "post" {
                if let Err(e) = save_terms(&state, id, &f).await {
                    return server_error(e);
                }
            }
            // Bila slug kembali ke nilai lama, hapus redirect yang menunjuk ke dirinya sendiri.
            let _ = sqlx::query("DELETE FROM redirects WHERE from_path = ?")
                .bind(format!("/{slug}"))
                .execute(&state.pool)
                .await;
            Redirect::to(&format!("/admin/{kind_path}")).into_response()
        }
        Err(e) => server_error(e),
    }
}

#[derive(Deserialize)]
pub struct DeleteForm {
    csrf: String,
}

pub async fn delete_post(
    State(state): State<AppState>,
    jar: CookieJar,
    Path((kind_path, id)): Path<(String, i64)>,
    Form(f): Form<DeleteForm>,
) -> Response {
    let user = match guard(&state, &jar).await {
        Ok(u) => u,
        Err(r) => return r,
    };
    let Some((kind, _)) = kind_of(&kind_path) else { return not_found() };
    let row = match load(&state, kind, id).await {
        Ok(Some(r)) => r,
        Ok(None) => return not_found(),
        Err(e) => return server_error(e),
    };
    if !can_manage(&user, kind, Some(row.0)) {
        return forbidden();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    match sqlx::query("DELETE FROM posts WHERE id = ? AND kind = ?").bind(id).bind(kind).execute(&state.pool).await {
        Ok(_) => Redirect::to(&format!("/admin/{kind_path}")).into_response(),
        Err(e) => server_error(e),
    }
}
