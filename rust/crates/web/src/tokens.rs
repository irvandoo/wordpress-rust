//! Token API pribadi: dibuat dan dicabut dari dasbor.

use crate::pages::{csrf_ok, current_user, html, issue_csrf, server_error};
use crate::{AppState, auth};
use askama::Template;
use axum::{
    Form,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;

pub struct TokenRow {
    id: i64,
    name: String,
    created: String,
    last_used: String,
}

#[derive(Template)]
#[template(path = "admin_tokens.html")]
struct TokensPage {
    csrf: String,
    rows: Vec<TokenRow>,
    new_token: Option<String>,
}

fn allowed(role: &str) -> bool {
    matches!(role, "admin" | "editor" | "author")
}

async fn render(state: &AppState, jar: CookieJar, user_id: i64, new_token: Option<String>) -> Response {
    let rows: Vec<(i64, String, String, Option<String>)> = match sqlx::query_as(
        "SELECT id, name, created_at, last_used FROM api_tokens WHERE user_id = ? ORDER BY id DESC",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let rows = rows
        .into_iter()
        .map(|(id, name, c, l)| TokenRow {
            id,
            name,
            created: c.chars().take(10).collect(),
            last_used: l.map(|d| d.chars().take(10).collect()).unwrap_or_else(|| "belum pernah".into()),
        })
        .collect();
    let (jar, csrf) = issue_csrf(state, jar);
    (jar, html(TokensPage { csrf, rows, new_token })).into_response()
}

pub async fn list(State(state): State<AppState>, jar: CookieJar) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !allowed(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    render(&state, jar, user.id, None).await
}

#[derive(Deserialize)]
pub struct CreateForm {
    csrf: String,
    name: String,
}

pub async fn create(State(state): State<AppState>, jar: CookieJar, Form(f): Form<CreateForm>) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !allowed(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    let name: String = f.name.trim().chars().take(60).collect();
    let name = if name.is_empty() { "token".to_string() } else { name };
    let token = format!("cms_{}", auth::random_token());
    if let Err(e) = sqlx::query("INSERT INTO api_tokens (user_id, name, token_hash) VALUES (?, ?, ?)")
        .bind(user.id)
        .bind(&name)
        .bind(auth::token_hash(&token))
        .execute(&state.pool)
        .await
    {
        return server_error(e);
    }
    render(&state, jar, user.id, Some(token)).await
}

#[derive(Deserialize)]
pub struct RevokeForm {
    csrf: String,
}

pub async fn revoke(State(state): State<AppState>, jar: CookieJar, Path(id): Path<i64>, Form(f): Form<RevokeForm>) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    // Hanya pemilik yang boleh mencabut tokennya.
    match sqlx::query("DELETE FROM api_tokens WHERE id = ? AND user_id = ?").bind(id).bind(user.id).execute(&state.pool).await {
        Ok(_) => Redirect::to("/admin/tokens").into_response(),
        Err(e) => server_error(e),
    }
}
