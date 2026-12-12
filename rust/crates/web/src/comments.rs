//! Komentar: formulir publik (honeypot, batas kecepatan, moderasi) dan antrean admin.

use crate::pages::{csrf_ok, current_user, html, issue_csrf, server_error};
use crate::ratelimit::{self, ClientIp};
use crate::{AppState, public};
use askama::Template;
use axum::{
    Extension, Form,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;

#[derive(Template)]
#[template(path = "comment_form.html")]
struct CommentFormPage {
    site: public::Site,
    post_id: i64,
    post_title: String,
    slug: String,
    csrf: String,
    notice: Option<String>,
    error: Option<String>,
    done: bool,
    author: String,
    email: String,
    body: String,
}

async fn post_info(state: &AppState, id: i64) -> Option<(String, String)> {
    sqlx::query_as(
        "SELECT title, slug FROM posts WHERE id = ? AND kind = 'post' AND status = 'published'
           AND published_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await
    .ok()
    .flatten()
}

pub async fn form_get(State(state): State<AppState>, jar: CookieJar, Path(id): Path<i64>) -> Response {
    let Some((title, slug)) = post_info(&state, id).await else { return StatusCode::NOT_FOUND.into_response() };
    let site = match public::site(&state).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let (jar, csrf) = issue_csrf(&state, jar);
    let page = CommentFormPage {
        site, post_id: id, post_title: title, slug, csrf, notice: None, error: None, done: false,
        author: String::new(), email: String::new(), body: String::new(),
    };
    (jar, html(page)).into_response()
}

#[derive(Deserialize)]
pub struct CommentForm {
    csrf: String,
    author: String,
    email: String,
    body: String,
    #[serde(default)]
    website: String,
}

fn email_ok(e: &str) -> bool {
    e.len() <= 254
        && !e.contains(char::is_whitespace)
        && e.split_once('@').is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.'))
}

pub async fn form_post(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    jar: CookieJar,
    Path(id): Path<i64>,
    Form(f): Form<CommentForm>,
) -> Response {
    let Some((title, slug)) = post_info(&state, id).await else { return StatusCode::NOT_FOUND.into_response() };
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid. Muat ulang halaman.").into_response();
    }
    if let Err(retry) = state.rl.hit(&format!("comment:{}", ip.0), 10, std::time::Duration::from_secs(600)) {
        return ratelimit::too_many(retry);
    }
    let site = match public::site(&state).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let author = f.author.trim().to_string();
    let email = f.email.trim().to_lowercase();
    let body = f.body.trim().to_string();
    let key = format!("c:{email}");

    let problem = if author.is_empty() || author.chars().count() > 100 {
        Some("Nama wajib diisi (maks. 100 karakter).")
    } else if !email_ok(&email) {
        Some("Alamat email tidak valid.")
    } else if body.chars().count() < 2 || body.chars().count() > 5000 {
        Some("Komentar 2-5000 karakter.")
    } else if state.limiter.is_locked(&key) {
        Some("Terlalu banyak komentar. Coba lagi nanti.")
    } else {
        None
    };
    let render = |jar: CookieJar, status: StatusCode, notice: Option<String>, error: Option<String>, done: bool| {
        let (jar, csrf) = issue_csrf(&state, jar);
        let page = CommentFormPage {
            site: public::Site::clone_for(&site), post_id: id, post_title: title.clone(), slug: slug.clone(), csrf,
            notice, error, done, author: f.author.clone(), email: f.email.clone(), body: f.body.clone(),
        };
        (status, jar, html(page)).into_response()
    };
    if let Some(msg) = problem {
        let code = if msg.starts_with("Terlalu") { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::UNPROCESSABLE_ENTITY };
        return render(jar, code, None, Some(msg.into()), false);
    }

    // Honeypot terisi => bot; disimpan sebagai spam, pengirim tidak diberi tahu.
    let links = body.matches("http://").count() + body.matches("https://").count();
    let status = if !f.website.is_empty() || links > 2 { "spam" } else { "pending" };
    state.limiter.record_failure(&key);
    if let Err(e) = sqlx::query("INSERT INTO comments (post_id, author, email, body, status) VALUES (?, ?, ?, ?, ?)")
        .bind(id)
        .bind(&author)
        .bind(&email)
        .bind(&body)
        .bind(status)
        .execute(&state.pool)
        .await
    {
        return server_error(e);
    }
    render(jar, StatusCode::OK, Some("Terima kasih! Komentar Anda menunggu moderasi.".into()), None, true)
}

// ---------- moderasi (admin/editor) ----------

pub struct CommentRow {
    id: i64,
    author: String,
    email: String,
    body: String,
    status: String,
    date: String,
    post_title: String,
    post_slug: String,
}

#[derive(Template)]
#[template(path = "admin_comments.html")]
struct ModerationPage {
    csrf: String,
    rows: Vec<CommentRow>,
}

#[derive(Deserialize)]
pub struct StatusQuery {
    status: Option<String>,
}

fn can_moderate(role: &str) -> bool {
    matches!(role, "admin" | "editor")
}

pub async fn queue(State(state): State<AppState>, jar: CookieJar, Query(q): Query<StatusQuery>) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !can_moderate(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    let status = match q.status.as_deref() {
        Some(s @ ("approved" | "spam" | "pending")) => s,
        _ => "pending",
    };
    let rows: Vec<(i64, String, String, String, String, String, String, String)> = match sqlx::query_as(
        "SELECT c.id, c.author, c.email, c.body, c.status, c.created_at, p.title, p.slug
         FROM comments c JOIN posts p ON p.id = c.post_id WHERE c.status = ?
         ORDER BY c.created_at DESC LIMIT 200",
    )
    .bind(status)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let rows = rows
        .into_iter()
        .map(|(id, author, email, body, status, d, post_title, post_slug)| CommentRow {
            id, author, email, body, status, date: d.chars().take(10).collect(), post_title, post_slug,
        })
        .collect();
    let (jar, csrf) = issue_csrf(&state, jar);
    (jar, html(ModerationPage { csrf, rows })).into_response()
}

#[derive(Deserialize)]
pub struct ModForm {
    csrf: String,
}

pub async fn moderate(
    State(state): State<AppState>,
    jar: CookieJar,
    Path((id, action)): Path<(i64, String)>,
    Form(f): Form<ModForm>,
) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !can_moderate(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    let res = match action.as_str() {
        "approve" => sqlx::query("UPDATE comments SET status = 'approved' WHERE id = ?").bind(id).execute(&state.pool).await,
        "spam" => sqlx::query("UPDATE comments SET status = 'spam' WHERE id = ?").bind(id).execute(&state.pool).await,
        "remove" => sqlx::query("DELETE FROM comments WHERE id = ?").bind(id).execute(&state.pool).await,
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    match res {
        Ok(_) => Redirect::to("/admin/comments").into_response(),
        Err(e) => server_error(e),
    }
}
