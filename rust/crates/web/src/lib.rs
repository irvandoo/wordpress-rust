//! Router HTTP (Axum): installer, login, dan area admin.

pub mod auth;
pub use pages::install_headless;
mod admin;
mod api;
mod comments;
mod content;
pub mod import;
mod media;
mod pages;
mod public;
mod ratelimit;
mod terms;
mod tokens;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use std::sync::{Arc, atomic::AtomicBool};
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

#[derive(Clone)]
pub struct AppState {
    pub pool: db::SqlitePool,
    pub installed: Arc<AtomicBool>,
    pub limiter: Arc<auth::LoginLimiter>,
    /// Tandai cookie `Secure` (aktifkan di belakang HTTPS).
    pub secure_cookies: bool,
    /// URL dasar situs (tanpa garis miring akhir), dipakai untuk canonical, sitemap, dan RSS.
    pub site_url: String,
    /// Folder penyimpanan unggahan media.
    pub uploads_dir: std::path::PathBuf,
    /// Pembatas kecepatan per IP.
    pub rl: Arc<ratelimit::RateLimiter>,
    /// Percayai `X-Forwarded-For` dari satu reverse proxy.
    pub trust_proxy: bool,
}

impl AppState {
    /// Membuat state dan membaca status instalasi dari database.
    pub async fn new(pool: db::SqlitePool, secure_cookies: bool) -> Result<Self, sqlx::Error> {
        let installed = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM options WHERE name = 'installed'")
            .fetch_one(&pool)
            .await?
            > 0;
        Ok(Self {
            pool,
            installed: Arc::new(AtomicBool::new(installed)),
            limiter: Arc::new(auth::LoginLimiter::default()),
            secure_cookies,
            site_url: "http://localhost:3000".into(),
            uploads_dir: "data/uploads".into(),
            rl: Arc::new(ratelimit::RateLimiter::default()),
            trust_proxy: false,
        })
    }

    pub fn with_site_url(mut self, url: &str) -> Self {
        self.site_url = url.trim_end_matches('/').to_string();
        self
    }

    pub fn with_uploads_dir(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.uploads_dir = dir.into();
        self
    }

    pub fn with_trust_proxy(mut self, on: bool) -> Self {
        self.trust_proxy = on;
        self
    }

    /// Membersihkan sesi kedaluwarsa dan entri pembatas lama (dipanggil berkala).
    pub async fn housekeeping(&self) {
        let _ = sqlx::query("DELETE FROM sessions WHERE expires_at < ?").bind(auth::now()).execute(&self.pool).await;
        self.rl.prune(std::time::Duration::from_secs(3600));
    }

    pub fn is_installed(&self) -> bool {
        self.installed.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// Sebelum instalasi, semua route (kecuali installer, health, dan CSS) diarahkan ke /install.
async fn require_install(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let open = matches!(path, "/install" | "/health" | "/static/style.css");
    if !state.is_installed() && !open {
        return Redirect::to("/install").into_response();
    }
    next.run(req).await
}

async fn security_headers(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let private = ["/admin", "/login", "/logout", "/install"].iter().any(|p| req.uri().path().starts_with(p));
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; img-src 'self' data: https:; frame-ancestors 'none'; form-action 'self'; base-uri 'none'"),
    );
    if state.secure_cookies {
        h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000; includeSubDomains"));
    }
    if private {
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    res
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(pages::health))
        .route("/static/style.css", get(pages::style))
        .route("/install", get(pages::install_get).post(pages::install_post))
        .route("/login", get(pages::login_get).post(pages::login_post))
        .route("/logout", post(pages::logout_post))
        .route("/", get(public::home))
        .route("/category/{slug}", get(public::category))
        .route("/tag/{slug}", get(public::tag))
        .route("/search", get(public::search))
        .route("/comment/{id}", get(comments::form_get).post(comments::form_post))
        .route("/feed.xml", get(public::feed))
        .route("/sitemap.xml", get(public::sitemap))
        .route("/robots.txt", get(public::robots))
        .route("/admin", get(pages::admin))
        .route("/uploads/{name}", get(media::serve))
        .route("/admin/media", get(media::list))
        .route("/admin/media-upload", post(media::upload).layer(DefaultBodyLimit::max(12 * 1024 * 1024)))
        .route("/admin/media-remove/{id}", post(media::remove))
        .route("/admin/tokens", get(tokens::list).post(tokens::create))
        .route("/admin/tokens/{id}/revoke", post(tokens::revoke))
        .route("/admin/comments", get(comments::queue))
        .route("/admin/moderate/{id}/{action}", post(comments::moderate))
        .route("/admin/{kind}", get(admin::list))
        .route("/admin/{kind}/new", get(admin::new_get).post(admin::new_post))
        .route("/admin/{kind}/{id}", get(admin::edit_get).post(admin::edit_post))
        .route("/admin/{kind}/{id}/delete", post(admin::delete_post))
        .merge(api::router().layer(middleware::from_fn_with_state(state.clone(), ratelimit::api_limit)))
        .fallback(public::fallback)
        .layer(middleware::from_fn_with_state(state.clone(), require_install))
        .layer(middleware::from_fn_with_state(state.clone(), security_headers))
        .layer(tower_http::timeout::TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            std::time::Duration::from_secs(30),
        ))
        .layer(middleware::from_fn_with_state(state.clone(), ratelimit::client_ip))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[cfg(test)]
mod tests;
