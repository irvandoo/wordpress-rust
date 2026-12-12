use anyhow::Result;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=debug".into()))
        .init();

    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/cms.db".into());
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let secure_cookies = std::env::var("COOKIE_SECURE").is_ok_and(|v| v == "1" || v == "true");
    std::fs::create_dir_all("data")?;

    let pool = db::connect(&database_url).await?;
    let site_url = std::env::var("SITE_URL").unwrap_or_else(|_| format!("http://{addr}"));
    let state = web::AppState::new(pool, secure_cookies).await?.with_site_url(&site_url)
        .with_uploads_dir(std::env::var("UPLOADS_DIR").unwrap_or_else(|_| "data/uploads".into()));
    if !state.is_installed() {
        tracing::info!("belum terpasang: buka http://{addr}/install");
    }
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, web::router(state)).await?;
    Ok(())
}
