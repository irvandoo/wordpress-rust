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
    String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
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
