use anyhow::{Context, Result, bail};
use tracing_subscriber::EnvFilter;

const USAGE: &str = "Penggunaan:
  web [serve]                                  jalankan server
  web install --title T --login L --email E    pasang tanpa browser (kata sandi dari env CMS_ADMIN_PASSWORD)
  web import-wp <url> [--limit N] [--no-media]  impor dari WordPress lewat REST API (+ komentar, gambar)
  web import-wxr <berkas.xml> [--no-media]     impor dari berkas ekspor WordPress (WXR)";

fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

async fn first_admin(pool: &db::SqlitePool) -> Result<i64> {
    sqlx::query_scalar("SELECT id FROM users WHERE role = 'admin' ORDER BY id LIMIT 1")
        .fetch_optional(pool)
        .await?
        .context("belum ada admin: jalankan `web install` atau buka /install terlebih dulu")
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=debug".into()))
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/cms.db".into());
    std::fs::create_dir_all("data")?;
    let pool = db::connect(&database_url).await?;

    match args.first().map(String::as_str) {
        None | Some("serve") => serve(pool).await,
        Some("install") => {
            let (Some(title), Some(login), Some(email)) = (flag(&args, "--title"), flag(&args, "--login"), flag(&args, "--email"))
            else {
                bail!("{USAGE}");
            };
            let password = std::env::var("CMS_ADMIN_PASSWORD").context("set env CMS_ADMIN_PASSWORD")?;
            if web::install_headless(&pool, &title, &login, &email, &password).await? {
                println!("Terpasang. Masuk di /login sebagai {login}.");
            } else {
                bail!("Situs sudah terpasang.");
            }
            Ok(())
        }
        Some("import-wp") => {
            let url = args.get(1).context(USAGE)?;
            let limit = flag(&args, "--limit").and_then(|v| v.parse().ok());
            let items = web::import::fetch_wp(url, limit).await?;
            println!("Diambil {} item dari {url}", items.len());
            let media = media_ctx(&args, Some(url.as_str()))?;
            report(web::import::run_import(&pool, &items, first_admin(&pool).await?, media.as_ref()).await?);
            Ok(())
        }
        Some("import-wxr") => {
            let path = args.get(1).context(USAGE)?;
            let xml = std::fs::read_to_string(path).with_context(|| format!("tidak bisa membaca {path}"))?;
            let items = web::import::parse_wxr(&xml)?;
            println!("Terbaca {} item dari {path}", items.len());
            let site = web::import::wxr_site_url(&xml);
            let media = media_ctx(&args, site.as_deref())?;
            report(web::import::run_import(&pool, &items, first_admin(&pool).await?, media.as_ref()).await?);
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

/// Konteks unduh gambar; nonaktif dengan `--no-media` atau bila alamat situs sumber tidak diketahui.
fn media_ctx(args: &[String], site: Option<&str>) -> Result<Option<web::import::MediaCtx>> {
    if args.iter().any(|a| a == "--no-media") {
        return Ok(None);
    }
    let Some(site) = site else {
        println!("Alamat situs sumber tidak diketahui; gambar tidak diunduh.");
        return Ok(None);
    };
    let dir = std::env::var("UPLOADS_DIR").unwrap_or_else(|_| "data/uploads".into());
    Ok(Some(web::import::MediaCtx::new(site, dir)?))
}

fn report(r: web::import::Report) {
    println!(
        "Dibuat: {}, dilewati (slug sudah ada): {}, redirect 301: {}, komentar: {}, gambar diunduh: {}",
        r.created, r.skipped, r.redirects, r.comments, r.media
    );
}

async fn serve(pool: db::SqlitePool) -> Result<()> {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".into());
    let secure_cookies = std::env::var("COOKIE_SECURE").is_ok_and(|v| v == "1" || v == "true");
    let site_url = std::env::var("SITE_URL").unwrap_or_else(|_| format!("http://{addr}"));
    let state = web::AppState::new(pool, secure_cookies)
        .await?
        .with_site_url(&site_url)
        .with_trust_proxy(std::env::var("TRUST_PROXY").is_ok_and(|v| v == "1" || v == "true"))
        .with_uploads_dir(std::env::var("UPLOADS_DIR").unwrap_or_else(|_| "data/uploads".into()));
    if !state.is_installed() {
        tracing::info!("belum terpasang: buka http://{addr}/install");
    }
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("listening on http://{addr}");
    let janitor = state.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            tick.tick().await;
            janitor.housekeeping().await;
        }
    });
    axum::serve(
        listener,
        web::router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
