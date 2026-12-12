//! Handler: health, installer, login/logout, dan dashboard admin.

use crate::{AppState, auth};
use askama::Template;
use crate::ratelimit::{self, ClientIp};
use axum::{
    Extension, Form, Json,
    extract::State,
    http::{StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

// ---------- template ----------

#[derive(Template)]
#[template(path = "install.html")]
struct InstallPage<'a> {
    csrf: &'a str,
    error: Option<&'a str>,
    site_title: &'a str,
    login: &'a str,
    email: &'a str,
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage<'a> {
    csrf: &'a str,
    error: Option<&'a str>,
    login: &'a str,
}

#[derive(Template)]
#[template(path = "admin.html")]
struct AdminPage<'a> {
    csrf: &'a str,
    site_title: &'a str,
    login: &'a str,
    role: &'a str,
}

pub(crate) fn html<T: Template>(t: T) -> Response {
    match t.render() {
        Ok(body) => Html(body).into_response(),
        Err(e) => {
            tracing::error!("render gagal: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

pub(crate) fn server_error(e: impl std::fmt::Display) -> Response {
    tracing::error!("{e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "Terjadi kesalahan pada server.").into_response()
}

// ---------- cookie / CSRF ----------

pub(crate) fn cookie(state: &AppState, name: &'static str, value: String, max_age_secs: i64) -> Cookie<'static> {
    Cookie::build((name, value))
        .path("/")
        .http_only(true)
        .same_site(SameSite::Strict)
        .secure(state.secure_cookies)
        .max_age(time_secs(max_age_secs))
        .build()
}

fn time_secs(s: i64) -> time::Duration {
    time::Duration::seconds(s)
}

/// Mengeluarkan token CSRF baru (double-submit cookie).
pub(crate) fn issue_csrf(state: &AppState, jar: CookieJar) -> (CookieJar, String) {
    let token = auth::random_token();
    (jar.add(cookie(state, auth::CSRF_COOKIE, token.clone(), 3600)), token)
}

pub(crate) fn csrf_ok(jar: &CookieJar, submitted: &str) -> bool {
    jar.get(auth::CSRF_COOKIE)
        .is_some_and(|c| !submitted.is_empty() && auth::constant_eq(c.value(), submitted))
}

pub(crate) async fn site_title(state: &AppState) -> String {
    sqlx::query_scalar::<_, String>("SELECT value FROM options WHERE name = 'site_title'")
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| "Situs".into())
}

// ---------- umum ----------

#[derive(Serialize)]
pub struct Health {
    status: &'static str,
    db: bool,
}

pub async fn health(State(state): State<AppState>) -> Json<Health> {
    let db_ok = state.pool.acquire().await.is_ok();
    Json(Health { status: if db_ok { "ok" } else { "degraded" }, db: db_ok })
}

pub async fn style() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=3600")],
        include_str!("../static/style.css"),
    )
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

// ---------- installer ----------

#[derive(Deserialize)]
pub struct InstallForm {
    csrf: String,
    site_title: String,
    login: String,
    email: String,
    password: String,
    password2: String,
}

pub async fn install_get(State(state): State<AppState>, jar: CookieJar) -> Response {
    if state.is_installed() {
        return Redirect::to("/login").into_response();
    }
    let (jar, csrf) = issue_csrf(&state, jar);
    (jar, html(InstallPage { csrf: &csrf, error: None, site_title: "", login: "", email: "" })).into_response()
}

fn validate_install(f: &InstallForm) -> Result<(), &'static str> {
    let title = f.site_title.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err("Judul situs wajib diisi (maks. 120 karakter).");
    }
    let login_ok = (3..=60).contains(&f.login.chars().count())
        && f.login.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !login_ok {
        return Err("Nama pengguna 3-60 karakter: huruf, angka, titik, garis bawah, atau strip.");
    }
    let email = f.email.trim();
    let email_ok = email.len() <= 254
        && email.split_once('@').is_some_and(|(l, d)| !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.'))
        && !email.contains(char::is_whitespace);
    if !email_ok {
        return Err("Alamat email tidak valid.");
    }
    if f.password.chars().count() < 12 {
        return Err("Kata sandi minimal 12 karakter.");
    }
    if f.password.len() > 256 {
        return Err("Kata sandi terlalu panjang.");
    }
    if ratelimit::weak_password(&f.password) {
        return Err("Kata sandi terlalu umum atau mudah ditebak.");
    }
    if f.password != f.password2 {
        return Err("Konfirmasi kata sandi tidak sama.");
    }
    Ok(())
}

pub async fn install_post(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    jar: CookieJar,
    Form(f): Form<InstallForm>,
) -> Response {
    if state.is_installed() {
        return (StatusCode::FORBIDDEN, "Situs sudah terpasang.").into_response();
    }
    if let Err(retry) = state.rl.hit(&format!("install:{}", ip.0), 20, std::time::Duration::from_secs(3600)) {
        return ratelimit::too_many(retry);
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid. Muat ulang halaman.").into_response();
    }
    if let Err(msg) = validate_install(&f) {
        let (jar, csrf) = issue_csrf(&state, jar);
        let page = html(InstallPage {
            csrf: &csrf,
            error: Some(msg),
            site_title: &f.site_title,
            login: &f.login,
            email: &f.email,
        });
        return (StatusCode::UNPROCESSABLE_ENTITY, jar, page).into_response();
    }

    let hash = match auth::hash_password(f.password.clone()).await {
        Ok(h) => h,
        Err(e) => return server_error(e),
    };

    match create_site(&state.pool, f.site_title.trim(), &f.login, f.email.trim(), &hash).await {
        Ok(true) => {
            state.installed.store(true, Ordering::Release);
            (jar.remove(Cookie::from(auth::CSRF_COOKIE)), Redirect::to("/login")).into_response()
        }
        Ok(false) => (StatusCode::FORBIDDEN, "Situs sudah terpasang.").into_response(),
        Err(e) => server_error(e),
    }
}

/// Membuat admin dan opsi situs secara atomik. `Ok(false)` bila sudah terpasang.
pub(crate) async fn create_site(pool: &db::SqlitePool, title: &str, login: &str, email: &str, hash: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    // Klaim "installed" lebih dulu; hanya satu permintaan yang berhasil.
    let claimed = sqlx::query("INSERT OR IGNORE INTO options (name, value) VALUES ('installed', '1')")
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if claimed == 0 {
        return Ok(false);
    }
    sqlx::query("INSERT INTO options (name, value) VALUES ('site_title', ?)")
        .bind(title)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO users (login, email, password_hash, role) VALUES (?, ?, ?, 'admin')")
        .bind(login)
        .bind(email)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

// ---------- login / logout ----------

#[derive(Deserialize)]
pub struct LoginForm {
    csrf: String,
    login: String,
    password: String,
}

pub async fn login_get(State(state): State<AppState>, jar: CookieJar) -> Response {
    if let Some(c) = jar.get(auth::SESSION_COOKIE) {
        if auth::user_for_session(&state.pool, c.value()).await.is_some() {
            return Redirect::to("/admin").into_response();
        }
    }
    let (jar, csrf) = issue_csrf(&state, jar);
    (jar, html(LoginPage { csrf: &csrf, error: None, login: "" })).into_response()
}

pub async fn login_post(
    State(state): State<AppState>,
    Extension(ip): Extension<ClientIp>,
    jar: CookieJar,
    Form(f): Form<LoginForm>,
) -> Response {
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid. Muat ulang halaman.").into_response();
    }
    if let Err(retry) = state.rl.hit(&format!("login:{}", ip.0), 30, std::time::Duration::from_secs(900)) {
        return ratelimit::too_many(retry);
    }
    let key = f.login.trim().to_lowercase();
    let fail = |state: &AppState, jar: CookieJar, msg: &str, status: StatusCode| {
        let (jar, csrf) = issue_csrf(state, jar);
        let page = html(LoginPage { csrf: &csrf, error: Some(msg), login: &f.login });
        (status, jar, page).into_response()
    };

    if state.limiter.is_locked(&key) {
        return fail(&state, jar, "Terlalu banyak percobaan. Coba lagi dalam 15 menit.", StatusCode::TOO_MANY_REQUESTS);
    }

    let row: Option<(i64, String)> =
        match sqlx::query_as("SELECT id, password_hash FROM users WHERE login = ? OR email = ?")
            .bind(key.as_str())
            .bind(key.as_str())
            .fetch_optional(&state.pool)
            .await
        {
            Ok(r) => r,
            Err(e) => return server_error(e),
        };

    let ok = auth::verify_password(f.password.clone(), row.as_ref().map(|r| r.1.clone())).await;
    let Some((user_id, _)) = row.filter(|_| ok) else {
        state.limiter.record_failure(&key);
        return fail(&state, jar, "Nama pengguna atau kata sandi salah.", StatusCode::UNAUTHORIZED);
    };

    state.limiter.reset(&key);
    let token = match auth::create_session(&state.pool, user_id).await {
        Ok(t) => t,
        Err(e) => return server_error(e),
    };
    let jar = jar.add(cookie(&state, auth::SESSION_COOKIE, token, auth::SESSION_TTL_SECS));
    (jar, Redirect::to("/admin")).into_response()
}

pub async fn logout_post(State(state): State<AppState>, jar: CookieJar, Form(f): Form<LogoutForm>) -> Response {
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    if let Some(c) = jar.get(auth::SESSION_COOKIE) {
        let _ = auth::delete_session(&state.pool, c.value()).await;
    }
    (jar.remove(Cookie::from(auth::SESSION_COOKIE)), Redirect::to("/login")).into_response()
}

#[derive(Deserialize)]
pub struct LogoutForm {
    csrf: String,
}

// ---------- admin ----------

pub(crate) async fn current_user(state: &AppState, jar: &CookieJar) -> Option<auth::CurrentUser> {
    match jar.get(auth::SESSION_COOKIE) {
        Some(c) => auth::user_for_session(&state.pool, c.value()).await,
        None => None,
    }
}

pub async fn admin(State(state): State<AppState>, jar: CookieJar) -> Response {
    let Some(user) = current_user(&state, &jar).await else {
        return Redirect::to("/login").into_response();
    };
    let title = site_title(&state).await;
    let (jar, csrf) = issue_csrf(&state, jar);
    (jar, html(AdminPage { csrf: &csrf, site_title: &title, login: &user.login, role: &user.role })).into_response()
}

/// Instalasi tanpa browser (CLI). `Ok(false)` bila situs sudah terpasang.
pub async fn install_headless(
    pool: &db::SqlitePool,
    title: &str,
    login: &str,
    email: &str,
    password: &str,
) -> anyhow::Result<bool> {
    let form = InstallForm {
        csrf: String::new(),
        site_title: title.into(),
        login: login.into(),
        email: email.into(),
        password: password.into(),
        password2: password.into(),
    };
    validate_install(&form).map_err(|m| anyhow::anyhow!(m))?;
    let hash = auth::hash_password(password.to_string()).await?;
    Ok(create_site(pool, title.trim(), login, email.trim(), &hash).await?)
}
