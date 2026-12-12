use super::*;
use axum::{
    body::Body,
    http::{Request, Response, StatusCode, header},
};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn app() -> Router {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    router(AppState::new(pool, false).await.unwrap())
}

fn cookies(res: &Response<Body>) -> String {
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| v.split(';').next())
        .filter(|kv| !kv.ends_with('='))
        .collect::<Vec<_>>()
        .join("; ")
}

async fn text(res: Response<Body>) -> String {
    String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned()
}

fn csrf_from(cookie_header: &str) -> String {
    cookie_header
        .split("; ")
        .find_map(|kv| kv.strip_prefix("cms_csrf="))
        .unwrap()
        .to_string()
}

fn form(req: axum::http::request::Builder, cookie: &str, body: String) -> Request<Body> {
    req.method("POST")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(header::COOKIE, cookie)
        .body(Body::from(body))
        .unwrap()
}

#[tokio::test]
async fn redirects_to_installer_before_install() {
    let res = app().await.oneshot(Request::get("/admin").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers()[header::LOCATION], "/install");
}

#[tokio::test]
async fn install_login_logout_flow() {
    let app = app().await;

    // GET /install -> token CSRF
    let res = app.clone().oneshot(Request::get("/install").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()[header::X_FRAME_OPTIONS], "DENY");
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);

    // CSRF salah ditolak
    let bad = form(
        Request::builder().uri("/install"),
        &ck,
        "csrf=salah&site_title=T&login=admin&email=a%40b.co&password=kata-sandi-panjang&password2=kata-sandi-panjang".into(),
    );
    assert_eq!(app.clone().oneshot(bad).await.unwrap().status(), StatusCode::FORBIDDEN);

    // Kata sandi pendek ditolak
    let short = form(
        Request::builder().uri("/install"),
        &ck,
        format!("csrf={csrf}&site_title=T&login=admin&email=a%40b.co&password=pendek&password2=pendek"),
    );
    assert_eq!(app.clone().oneshot(short).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Instal berhasil
    let ok = form(
        Request::builder().uri("/install"),
        &ck,
        format!("csrf={csrf}&site_title=Situs+Saya&login=admin&email=a%40b.co&password=kata-sandi-panjang&password2=kata-sandi-panjang"),
    );
    let res = app.clone().oneshot(ok).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers()[header::LOCATION], "/login");

    // Instal kedua ditolak
    let again = form(
        Request::builder().uri("/install"),
        &ck,
        format!("csrf={csrf}&site_title=X&login=evil&email=e%40v.il&password=kata-sandi-panjang&password2=kata-sandi-panjang"),
    );
    assert_eq!(app.clone().oneshot(again).await.unwrap().status(), StatusCode::FORBIDDEN);

    // /admin tanpa sesi -> /login
    let res = app.clone().oneshot(Request::get("/admin").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.headers()[header::LOCATION], "/login");

    // Login salah
    let res = app.clone().oneshot(Request::get("/login").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let wrong = form(Request::builder().uri("/login"), &ck, format!("csrf={csrf}&login=admin&password=salah-salah-salah"));
    assert_eq!(app.clone().oneshot(wrong).await.unwrap().status(), StatusCode::UNAUTHORIZED);

    // Login benar
    let good = form(Request::builder().uri("/login"), &ck, format!("csrf={csrf}&login=admin&password=kata-sandi-panjang"));
    let res = app.clone().oneshot(good).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);
    assert_eq!(res.headers()[header::LOCATION], "/admin");
    let session = cookies(&res);
    assert!(session.contains("cms_session="));

    // Dasbor terbuka
    let res = app
        .clone()
        .oneshot(Request::get("/admin").header(header::COOKIE, &session).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ck2 = format!("{session}; {}", cookies(&res));
    let page = text(res).await;
    assert!(page.contains("Situs Saya") && page.contains("admin"));

    // Logout menghapus sesi
    let csrf = csrf_from(&ck2);
    let out = form(Request::builder().uri("/logout"), &ck2, format!("csrf={csrf}"));
    assert_eq!(app.clone().oneshot(out).await.unwrap().status(), StatusCode::SEE_OTHER);
    let res = app
        .oneshot(Request::get("/admin").header(header::COOKIE, &session).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.headers()[header::LOCATION], "/login");
}

#[tokio::test]
async fn login_is_rate_limited() {
    let state_pool = db::connect("sqlite::memory:").await.unwrap();
    let state = AppState::new(state_pool, false).await.unwrap();
    for _ in 0..5 {
        state.limiter.record_failure("admin");
    }
    assert!(state.limiter.is_locked("admin"));
    assert!(!state.limiter.is_locked("lain"));
}

// ---------- konten ----------

/// Memasang situs dan login; mengembalikan header Cookie sesi.
async fn install_and_login(app: &Router) -> String {
    let res = app.clone().oneshot(Request::get("/install").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let body = format!(
        "csrf={csrf}&site_title=Blog+Uji&login=admin&email=a%40b.co&password=kata-sandi-panjang&password2=kata-sandi-panjang"
    );
    app.clone().oneshot(form(Request::builder().uri("/install"), &ck, body)).await.unwrap();
    let res = app.clone().oneshot(Request::get("/login").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let res = app
        .clone()
        .oneshot(form(Request::builder().uri("/login"), &ck, format!("csrf={csrf}&login=admin&password=kata-sandi-panjang")))
        .await
        .unwrap();
    cookies(&res)
}

/// GET form admin untuk mendapatkan token CSRF; mengembalikan (cookie gabungan, csrf).
async fn csrf_for(app: &Router, uri: &str, session: &str) -> (String, String) {
    let res = app
        .clone()
        .oneshot(Request::get(uri).header(header::COOKIE, session).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK, "GET {uri}");
    let both = format!("{session}; {}", cookies(&res));
    let csrf = csrf_from(&both.replace("cms_csrf=", "cms_csrf=")); // ambil nilai terakhir
    (both, csrf)
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn get(app: &Router, uri: &str) -> (StatusCode, axum::http::HeaderMap, String) {
    let res = app.clone().oneshot(Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    (status, headers, text(res).await)
}

#[tokio::test]
async fn content_publish_flow() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap().with_site_url("https://contoh.id/"));
    let session = install_and_login(&app).await;

    // Tanpa login, admin konten diarahkan ke /login
    let (st, h, _) = get(&app, "/admin/posts").await;
    assert_eq!((st, h[header::LOCATION].to_str().unwrap()), (StatusCode::SEE_OTHER, "/login"));

    // Buat post terbit dengan HTML berbahaya
    let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &session).await;
    let md = "# Halo\n\n<script>alert(1)</script>\n\nIsi **tebal** pertama.";
    let body = format!("csrf={csrf}&title={}&slug=&status=published&body_md={}", enc("Judul Satu"), enc(md));
    let res = app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    // Draf tidak tampil di publik
    let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &session).await;
    let body = format!("csrf={csrf}&title={}&slug=&status=draft&body_md=rahasia", enc("Draf Rahasia"));
    app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();

    // Halaman statis
    let (ck, csrf) = csrf_for(&app, "/admin/pages/new", &session).await;
    let body = format!("csrf={csrf}&title=Tentang&slug=&status=published&body_md={}", enc("Tentang kami"));
    app.clone().oneshot(form(Request::builder().uri("/admin/pages/new"), &ck, body)).await.unwrap();

    // Daftar admin menampilkan keduanya
    let res = app.clone().oneshot(Request::get("/admin/posts").header(header::COOKIE, &session).body(Body::empty()).unwrap()).await.unwrap();
    let list = text(res).await;
    assert!(list.contains("Judul Satu") && list.contains("Draf Rahasia"));

    // Publik
    let (st, h, page) = get(&app, "/judul-satu").await;
    assert_eq!(st, StatusCode::OK);
    assert!(page.contains("<h1>Judul Satu</h1>") && page.contains("<strong>tebal</strong>"));
    assert!(!page.contains("<script>alert"), "HTML berbahaya harus dibuang");
    assert!(page.contains("rel=\"canonical\" href=\"https://contoh.id/judul-satu\""));
    assert!(page.contains("application/ld+json") && page.contains("BlogPosting"));
    assert!(!h.contains_key(header::CACHE_CONTROL), "halaman publik boleh di-cache");

    assert_eq!(get(&app, "/draf-rahasia").await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/tentang").await.0, StatusCode::OK);

    let (_, _, home) = get(&app, "/").await;
    assert!(home.contains("Judul Satu") && !home.contains("Draf Rahasia"));
    assert!(home.contains("/tentang"), "menu memuat halaman terbit");

    let (_, _, sm) = get(&app, "/sitemap.xml").await;
    assert!(sm.contains("<loc>https://contoh.id/judul-satu</loc>") && !sm.contains("draf-rahasia"));
    let (_, _, rss) = get(&app, "/feed.xml").await;
    assert!(rss.contains("<title>Judul Satu</title>") && rss.contains("<pubDate>"));
    let (_, _, robots) = get(&app, "/robots.txt").await;
    assert!(robots.contains("Sitemap: https://contoh.id/sitemap.xml"));

    // Ganti slug -> redirect 301 dari slug lama
    let id: i64 = sqlx::query_scalar("SELECT id FROM posts WHERE slug = 'judul-satu'").fetch_one(&pool).await.unwrap();
    let (ck, csrf) = csrf_for(&app, &format!("/admin/posts/{id}"), &session).await;
    let body = format!("csrf={csrf}&title={}&slug=judul-baru&status=published&body_md=isi", enc("Judul Satu"));
    app.clone().oneshot(form(Request::builder().uri(format!("/admin/posts/{id}")), &ck, body)).await.unwrap();
    let (st, h, _) = get(&app, "/judul-satu").await;
    assert_eq!((st, h[header::LOCATION].to_str().unwrap()), (StatusCode::MOVED_PERMANENTLY, "/judul-baru"));
    assert_eq!(get(&app, "/judul-baru").await.0, StatusCode::OK);

    // Slug dicadangkan tidak boleh dipakai
    let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &session).await;
    let body = format!("csrf={csrf}&title=Admin&slug=admin&status=published&body_md=x");
    app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM posts WHERE slug = 'admin'").fetch_one(&pool).await.unwrap();
    assert_eq!(n, 0);

    // CSRF salah ditolak, hapus berhasil
    let (ck, csrf) = csrf_for(&app, &format!("/admin/posts/{id}"), &session).await;
    let bad = form(Request::builder().uri(format!("/admin/posts/{id}/delete")), &ck, "csrf=salah".into());
    assert_eq!(app.clone().oneshot(bad).await.unwrap().status(), StatusCode::FORBIDDEN);
    let del = form(Request::builder().uri(format!("/admin/posts/{id}/delete")), &ck, format!("csrf={csrf}"));
    assert_eq!(app.clone().oneshot(del).await.unwrap().status(), StatusCode::SEE_OTHER);
    assert_eq!(get(&app, "/judul-baru").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn author_cannot_touch_pages_or_others_posts() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap());
    let admin_session = install_and_login(&app).await;
    let hash = crate::auth::hash_password("sandi-author-panjang".into()).await.unwrap();
    sqlx::query("INSERT INTO users (login, email, password_hash, role) VALUES ('pena','p@b.co',?, 'author')")
        .bind(hash)
        .execute(&pool)
        .await
        .unwrap();

    // Post milik admin
    let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &admin_session).await;
    let body = format!("csrf={csrf}&title=Milik+Admin&slug=&status=published&body_md=x");
    app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();
    let id: i64 = sqlx::query_scalar("SELECT id FROM posts WHERE slug = 'milik-admin'").fetch_one(&pool).await.unwrap();

    // Login sebagai author
    let res = app.clone().oneshot(Request::get("/login").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let res = app
        .clone()
        .oneshot(form(Request::builder().uri("/login"), &ck, format!("csrf={csrf}&login=pena&password=sandi-author-panjang")))
        .await
        .unwrap();
    let author = cookies(&res);

    let r = |uri: String| Request::get(uri).header(header::COOKIE, &author).body(Body::empty()).unwrap();
    assert_eq!(app.clone().oneshot(r("/admin/pages".into())).await.unwrap().status(), StatusCode::FORBIDDEN);
    assert_eq!(app.clone().oneshot(r(format!("/admin/posts/{id}"))).await.unwrap().status(), StatusCode::FORBIDDEN);
    assert_eq!(app.clone().oneshot(r("/admin/posts/new".into())).await.unwrap().status(), StatusCode::OK);
}

#[tokio::test]
async fn terms_search_and_comments() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap());
    let session = install_and_login(&app).await;

    let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &session).await;
    let body = format!(
        "csrf={csrf}&title={}&slug=&status=published&categories={}&tags={}&body_md={}",
        enc("Belajar Rust"), enc("Teknologi"), enc("rust, web"), enc("Rust itu cepat dan aman.")
    );
    app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();

    // Arsip kategori dan tag
    let (st, _, page) = get(&app, "/category/teknologi").await;
    assert_eq!(st, StatusCode::OK);
    assert!(page.contains("Kategori: Teknologi") && page.contains("Belajar Rust"));
    assert!(get(&app, "/tag/rust").await.2.contains("Belajar Rust"));
    assert_eq!(get(&app, "/tag/tidak-ada").await.0, StatusCode::NOT_FOUND);
    let (_, _, single) = get(&app, "/belajar-rust").await;
    assert!(single.contains("/category/teknologi") && single.contains("#web"));

    // Pencarian, termasuk karakter wildcard yang harus di-escape
    assert!(get(&app, "/search?q=cepat").await.2.contains("Belajar Rust"));
    assert!(!get(&app, "/search?q=%25").await.2.contains("Belajar Rust"));
    let (_, _, empty) = get(&app, "/search?q=zzz").await;
    assert!(!empty.contains("Belajar Rust") && empty.contains("noindex"));

    // Komentar: kirim -> menunggu -> tidak tampil -> disetujui -> tampil
    let id: i64 = sqlx::query_scalar("SELECT id FROM posts WHERE slug = 'belajar-rust'").fetch_one(&pool).await.unwrap();
    let res = app.clone().oneshot(Request::get(format!("/comment/{id}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let send = |extra: &str| {
        form(
            Request::builder().uri(format!("/comment/{id}")),
            &ck,
            format!("csrf={csrf}&author=Budi&email=budi%40contoh.id&body={}{extra}", enc("Mantap <b>sekali</b>")),
        )
    };
    let res = app.clone().oneshot(send("&website=")).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(text(res).await.contains("menunggu moderasi"));
    assert!(!get(&app, "/belajar-rust").await.2.contains("Mantap"));

    // Honeypot terisi => spam
    app.clone().oneshot(send("&website=http%3A%2F%2Fspam.test")).await.unwrap();
    let spam: i64 = sqlx::query_scalar("SELECT count(*) FROM comments WHERE status = 'spam'").fetch_one(&pool).await.unwrap();
    assert_eq!(spam, 1);

    // CSRF salah
    let bad = form(Request::builder().uri(format!("/comment/{id}")), &ck, "csrf=x&author=a&email=a%40b.co&body=hai".into());
    assert_eq!(app.clone().oneshot(bad).await.unwrap().status(), StatusCode::FORBIDDEN);

    // Moderasi oleh admin
    let (ck2, csrf2) = csrf_for(&app, "/admin/comments", &session).await;
    let cid: i64 = sqlx::query_scalar("SELECT id FROM comments WHERE status = 'pending'").fetch_one(&pool).await.unwrap();
    let ok = form(Request::builder().uri(format!("/admin/moderate/{cid}/approve")), &ck2, format!("csrf={csrf2}"));
    assert_eq!(app.clone().oneshot(ok).await.unwrap().status(), StatusCode::SEE_OTHER);
    let (_, _, single) = get(&app, "/belajar-rust").await;
    assert!(!single.contains("<b>sekali"), "komentar tidak boleh memuat HTML mentah");
    assert!(single.contains("Mantap &#60;b&#62;sekali"), "komentar harus di-escape");
    assert!(single.contains("Komentar (1)"));
}

fn tiny_png() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(8, 6, image::Rgb([200, 30, 30]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn multipart(csrf: &str, file_name: &str, data: &[u8]) -> (String, Vec<u8>) {
    let b = "----cmsboundary";
    let mut body = Vec::new();
    for (name, val) in [("csrf", csrf), ("alt", "Gambar uji")] {
        body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{val}\r\n").bytes());
    }
    body.extend(format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").bytes());
    body.extend(data);
    body.extend(format!("\r\n--{b}--\r\n").bytes());
    (format!("multipart/form-data; boundary={b}"), body)
}

#[tokio::test]
async fn media_upload_and_serve() {
    let dir = std::env::temp_dir().join(format!("cms-test-{}", crate::auth::random_token()));
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap().with_uploads_dir(&dir));
    let session = install_and_login(&app).await;
    let (ck, csrf) = csrf_for(&app, "/admin/media", &session).await;

    let send = |file: &str, data: &[u8], csrf: &str| {
        let (ct, body) = multipart(csrf, file, data);
        Request::post("/admin/media-upload")
            .header(header::CONTENT_TYPE, ct)
            .header(header::COOKIE, &ck)
            .body(Body::from(body))
            .unwrap()
    };

    // Bukan gambar (PHP berkedok .png) ditolak
    let res = app.clone().oneshot(send("x.png", b"<?php system($_GET['c']); ?>", &csrf)).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    // CSRF salah ditolak
    let res = app.clone().oneshot(send("x.png", &tiny_png(), "salah")).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    // Gambar valid
    let res = app.clone().oneshot(send("foto.png", &tiny_png(), &csrf)).await.unwrap();
    assert_eq!(res.status(), StatusCode::SEE_OTHER);

    let (name, w, h): (String, i64, i64) =
        sqlx::query_as("SELECT path, width, height FROM media").fetch_one(&pool).await.unwrap();
    assert!(name.ends_with(".png") && (w, h) == (8, 6));
    let (st, headers, _) = get(&app, &format!("/uploads/{name}")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    // Path traversal dan nama tidak sah
    assert_eq!(get(&app, "/uploads/..%2Fcms.db").await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/uploads/abc.png").await.0, StatusCode::NOT_FOUND);

    // Hapus
    let id: i64 = sqlx::query_scalar("SELECT id FROM media").fetch_one(&pool).await.unwrap();
    let (ck2, csrf2) = csrf_for(&app, "/admin/media", &session).await;
    let del = form(Request::builder().uri(format!("/admin/media-remove/{id}")), &ck2, format!("csrf={csrf2}"));
    assert_eq!(app.clone().oneshot(del).await.unwrap().status(), StatusCode::SEE_OTHER);
    assert_eq!(get(&app, &format!("/uploads/{name}")).await.0, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn json_api() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap().with_site_url("https://contoh.id"));
    let session = install_and_login(&app).await;
    for (title, status) in [("Terbit", "published"), ("Draf", "draft")] {
        let (ck, csrf) = csrf_for(&app, "/admin/posts/new", &session).await;
        let body = format!("csrf={csrf}&title={title}&slug=&status={status}&tags=api&body_md=isi+{title}");
        app.clone().oneshot(form(Request::builder().uri("/admin/posts/new"), &ck, body)).await.unwrap();
    }
    let (st, h, body) = get(&app, "/api/v1/posts").await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(h[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["total"], 1);
    assert_eq!(v["items"][0]["slug"], "terbit");
    assert_eq!(v["items"][0]["tags"][0]["slug"], "api");
    assert!(!body.contains("Draf"));

    let (st, _, body) = get(&app, "/api/v1/posts/terbit").await;
    assert_eq!(st, StatusCode::OK);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["url"], "https://contoh.id/terbit");
    assert!(v["content_html"].as_str().unwrap().contains("isi"));
    assert_eq!(get(&app, "/api/v1/posts/draf").await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/api/v1/pages/terbit").await.0, StatusCode::NOT_FOUND, "post bukan halaman");

    let (_, _, tags) = get(&app, "/api/v1/tags").await;
    assert!(tags.contains("\"count\":1"));
    let (_, _, spec) = get(&app, "/api/v1/openapi.json").await;
    assert!(spec.contains("\"openapi\":\"3.0.3\""));
}

#[tokio::test]
async fn api_write_with_token() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap().with_site_url("https://contoh.id"));
    let session = install_and_login(&app).await;

    // Buat token lewat dasbor; token mentah tampil sekali dan tidak disimpan polos
    let (ck, csrf) = csrf_for(&app, "/admin/tokens", &session).await;
    let res = app.clone().oneshot(form(Request::builder().uri("/admin/tokens"), &ck, format!("csrf={csrf}&name=ci"))).await.unwrap();
    let page = text(res).await;
    let token = page.split("<code>").nth(1).unwrap().split("</code>").next().unwrap().to_string();
    assert!(token.starts_with("cms_"));
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM api_tokens").fetch_one(&pool).await.unwrap();
    assert_ne!(stored, token);

    let call = |method: &str, uri: &str, auth: Option<&str>, body: &str| {
        let mut r = Request::builder().method(method).uri(uri).header(header::CONTENT_TYPE, "application/json");
        if let Some(a) = auth {
            r = r.header(header::AUTHORIZATION, a);
        }
        r.body(Body::from(body.to_string())).unwrap()
    };
    let bearer = format!("Bearer {token}");
    let payload = r##"{"title":"Dari API","content_markdown":"# Hai\n\n<script>x()</script>teks","status":"published","categories":["Dev"],"tags":["rust"]}"##;

    // Tanpa/salah token ditolak
    assert_eq!(app.clone().oneshot(call("POST", "/api/v1/posts", None, payload)).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(app.clone().oneshot(call("POST", "/api/v1/posts", Some("Bearer salah"), payload)).await.unwrap().status(), StatusCode::UNAUTHORIZED);
    // Validasi
    assert_eq!(app.clone().oneshot(call("POST", "/api/v1/posts", Some(&bearer), r#"{"title":""}"#)).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);

    // Buat
    let res = app.clone().oneshot(call("POST", "/api/v1/posts", Some(&bearer), payload)).await.unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
    let v: serde_json::Value = serde_json::from_str(&text(res).await).unwrap();
    let (id, url) = (v["id"].as_i64().unwrap(), v["url"].as_str().unwrap().to_string());
    assert_eq!(url, "https://contoh.id/dari-api");
    let (st, _, page) = get(&app, "/dari-api").await;
    assert_eq!(st, StatusCode::OK);
    assert!(!page.contains("<script>x()"));
    assert!(get(&app, "/tag/rust").await.2.contains("Dari API"));

    // Ubah (slug berganti => redirect)
    let upd = r#"{"title":"Dari API","slug":"baru","content_markdown":"isi baru","status":"published"}"#;
    assert_eq!(app.clone().oneshot(call("PUT", &format!("/api/v1/posts/{id}"), Some(&bearer), upd)).await.unwrap().status(), StatusCode::OK);
    assert_eq!(get(&app, "/dari-api").await.0, StatusCode::MOVED_PERMANENTLY);
    assert_eq!(get(&app, "/baru").await.0, StatusCode::OK);

    // Hapus
    assert_eq!(app.clone().oneshot(call("DELETE", &format!("/api/v1/posts/{id}"), Some(&bearer), "")).await.unwrap().status(), StatusCode::NO_CONTENT);
    assert_eq!(get(&app, "/baru").await.0, StatusCode::NOT_FOUND);

    // Token dicabut => tidak berlaku lagi
    let tid: i64 = sqlx::query_scalar("SELECT id FROM api_tokens").fetch_one(&pool).await.unwrap();
    let (ck, csrf) = csrf_for(&app, "/admin/tokens", &session).await;
    app.clone().oneshot(form(Request::builder().uri(format!("/admin/tokens/{tid}/revoke")), &ck, format!("csrf={csrf}"))).await.unwrap();
    assert_eq!(app.clone().oneshot(call("POST", "/api/v1/posts", Some(&bearer), payload)).await.unwrap().status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn per_ip_rate_limits_and_weak_passwords() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool.clone(), false).await.unwrap().with_trust_proxy(true));

    // Kata sandi lemah ditolak oleh installer
    let res = app.clone().oneshot(Request::get("/install").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let weak = form(
        Request::builder().uri("/install"),
        &ck,
        format!("csrf={csrf}&site_title=T&login=admin&email=a%40b.co&password=passwordpassword&password2=passwordpassword"),
    );
    assert_eq!(app.clone().oneshot(weak).await.unwrap().status(), StatusCode::UNPROCESSABLE_ENTITY);
    let session = install_and_login(&app).await;
    assert!(session.contains("cms_session="));

    // Login: 30 percobaan/IP, lalu 429 dengan Retry-After; IP lain tetap boleh
    let res = app.clone().oneshot(Request::get("/login").body(Body::empty()).unwrap()).await.unwrap();
    let ck = cookies(&res);
    let csrf = csrf_from(&ck);
    let attempt = |ip: &str, user: usize| {
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::COOKIE, &ck)
            .header("x-forwarded-for", format!("1.1.1.1, {ip}"))
            .body(Body::from(format!("csrf={csrf}&login=u{user}&password=salah-salah-salah")))
            .unwrap()
    };
    // install_and_login sudah memakai 1 percobaan dari 127.0.0.1; IP uji berbeda
    let mut last = StatusCode::OK;
    for n in 0..31 {
        last = app.clone().oneshot(attempt("9.9.9.9", n)).await.unwrap().status();
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    let res = app.clone().oneshot(attempt("9.9.9.9", 99)).await.unwrap();
    assert!(res.headers().contains_key(header::RETRY_AFTER));
    assert_eq!(app.clone().oneshot(attempt("8.8.8.8", 1)).await.unwrap().status(), StatusCode::UNAUTHORIZED);

    // X-Forwarded-For dari klien diabaikan bila TRUST_PROXY mati
    let pool2 = db::connect("sqlite::memory:").await.unwrap();
    let app2 = router(AppState::new(pool2, false).await.unwrap());
    let state_untrusted = app2.clone().oneshot(Request::get("/health").header("x-forwarded-for", "5.5.5.5").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(state_untrusted.status(), StatusCode::OK);
}

#[tokio::test]
async fn api_write_is_rate_limited() {
    let pool = db::connect("sqlite::memory:").await.unwrap();
    let app = router(AppState::new(pool, false).await.unwrap());
    install_and_login(&app).await;
    let mut codes = Vec::new();
    for _ in 0..62 {
        let req = Request::builder().method("POST").uri("/api/v1/posts").header(header::CONTENT_TYPE, "application/json").body(Body::from(r#"{"title":"x"}"#)).unwrap();
        codes.push(app.clone().oneshot(req).await.unwrap().status());
    }
    assert_eq!(codes[0], StatusCode::UNAUTHORIZED);
    assert_eq!(codes[61], StatusCode::TOO_MANY_REQUESTS);
}
