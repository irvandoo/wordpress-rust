//! Unggahan media: validasi isi gambar, pembersihan metadata, dan penyajian aman.

use crate::pages::{csrf_ok, current_user, html, issue_csrf, server_error};
use crate::{AppState, auth};
use askama::Template;
use axum::{
    Form,
    extract::{Multipart, Path, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use image::{ImageFormat, ImageReader, imageops::FilterType};
use sqlx::SqlitePool;
use std::path::Path as FsPath;
use serde::Deserialize;
use std::io::Cursor;

const MAX_BYTES: usize = 10 * 1024 * 1024;
const MAX_DIM: u32 = 12_000;
const MAX_SIDE: u32 = 2400;
/// Lebar thumbnail yang dibuat bila gambar lebih lebar.
pub(crate) const THUMB_WIDTHS: [u32; 2] = [480, 1200];

pub struct MediaRow {
    id: i64,
    url: String,
    alt: String,
    thumb: String,
    width: i64,
    height: i64,
    kb: i64,
}

#[derive(Template)]
#[template(path = "admin_media.html")]
struct MediaPage {
    csrf: String,
    error: Option<String>,
    rows: Vec<MediaRow>,
}

async fn page(state: &AppState, jar: CookieJar, status: StatusCode, error: Option<String>) -> Response {
    let rows: Vec<(i64, String, String, i64, i64, i64)> = match sqlx::query_as(
        "SELECT id, path, alt, width, height, size FROM media ORDER BY id DESC LIMIT 200",
    )
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let rows = rows
        .into_iter()
        .map(|(id, path, alt, width, height, size)| MediaRow {
            id,
            thumb: if width > THUMB_WIDTHS[0] as i64 { thumb_name(&path, THUMB_WIDTHS[0]) } else { path.clone() },
            url: format!("/uploads/{path}"),
            alt,
            width,
            height,
            kb: size / 1024,
        })
        .collect();
    let (jar, csrf) = issue_csrf(state, jar);
    (status, jar, html(MediaPage { csrf, error, rows })).into_response()
}

fn can_upload(role: &str) -> bool {
    matches!(role, "admin" | "editor" | "author")
}

pub async fn list(State(state): State<AppState>, jar: CookieJar) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !can_upload(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    page(&state, jar, StatusCode::OK, None).await
}

pub(crate) struct Processed {
    pub ext: &'static str,
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// (lebar, byte) thumbnail yang lebih kecil dari gambar asli.
    pub thumbs: Vec<(u32, Vec<u8>)>,
}

fn encode(img: &image::DynamicImage, format: ImageFormat) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    if format == ImageFormat::Jpeg {
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
        image::DynamicImage::ImageRgb8(img.to_rgb8()).write_with_encoder(enc).map_err(|_| "Gagal memproses gambar.")?;
    } else {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(|_| "Gagal memproses gambar.")?;
    }
    Ok(out)
}

/// Memvalidasi dan membersihkan gambar, serta membuat thumbnail.
pub(crate) fn process_image(bytes: &[u8]) -> Result<Processed, &'static str> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|_| "Berkas bukan gambar.")?;
    let format = reader.format().ok_or("Format gambar tidak dikenali.")?;
    let ext = match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Gif => "gif",
        ImageFormat::WebP => "webp",
        _ => return Err("Hanya PNG, JPEG, GIF, atau WebP."),
    };
    let (w, h) = reader.into_dimensions().map_err(|_| "Gambar rusak.")?;
    if w == 0 || h == 0 || w > MAX_DIM || h > MAX_DIM {
        return Err("Dimensi gambar terlalu besar (maks. 12000 px).");
    }
    // GIF (animasi) dan WebP disimpan apa adanya setelah lolos validasi dimensi dan dekode.
    let mut img = image::load_from_memory_with_format(bytes, format).map_err(|_| "Gambar rusak.")?;
    if matches!(format, ImageFormat::Gif | ImageFormat::WebP) {
        return Ok(Processed { ext, data: bytes.to_vec(), width: w, height: h, thumbs: Vec::new() });
    }
    // PNG/JPEG dikodekan ulang: metadata (EXIF/GPS) hilang dan ukuran dibatasi.
    if w > MAX_SIDE || h > MAX_SIDE {
        img = img.resize(MAX_SIDE, MAX_SIDE, FilterType::Lanczos3);
    }
    let (w, h) = (img.width(), img.height());
    let data = encode(&img, format)?;
    let mut thumbs = Vec::new();
    for tw in THUMB_WIDTHS {
        if w > tw {
            let small = img.resize(tw, 20_000, FilterType::Lanczos3);
            thumbs.push((tw, encode(&small, format)?));
        }
    }
    Ok(Processed { ext, data, width: w, height: h, thumbs })
}

pub(crate) enum StoreError {
    /// Berkas ditolak (pesan aman ditampilkan ke pengguna).
    Rejected(String),
    Internal(String),
}

pub(crate) fn thumb_name(name: &str, width: u32) -> String {
    match name.split_once('.') {
        Some((stem, ext)) => format!("{stem}-w{width}.{ext}"),
        None => name.to_string(),
    }
}

/// Memproses gambar, menyimpan berkas dan thumbnail, lalu mencatatnya di tabel media.
/// Dipakai bersama oleh unggahan dasbor dan impor WordPress.
pub(crate) async fn store(
    pool: &SqlitePool,
    dir: &FsPath,
    original: &str,
    alt: &str,
    bytes: Vec<u8>,
) -> Result<String, StoreError> {
    let p = match tokio::task::spawn_blocking(move || process_image(&bytes)).await {
        Ok(Ok(p)) => p,
        Ok(Err(msg)) => return Err(StoreError::Rejected(msg.into())),
        Err(e) => return Err(StoreError::Internal(e.to_string())),
    };
    let internal = |e: &dyn std::fmt::Display| StoreError::Internal(e.to_string());
    let stem = auth::random_token()[..24].to_string();
    let name = format!("{stem}.{}", p.ext);
    tokio::fs::create_dir_all(dir).await.map_err(|e| internal(&e))?;
    tokio::fs::write(dir.join(&name), &p.data).await.map_err(|e| internal(&e))?;
    for (tw, data) in &p.thumbs {
        tokio::fs::write(dir.join(thumb_name(&name, *tw)), data).await.map_err(|e| internal(&e))?;
    }
    sqlx::query("INSERT INTO media (path, mime, alt, original_name, size, width, height) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(&name)
        .bind(mime(p.ext))
        .bind(alt)
        .bind(original)
        .bind(p.data.len() as i64)
        .bind(p.width as i64)
        .bind(p.height as i64)
        .execute(pool)
        .await
        .map_err(|e| internal(&e))?;
    Ok(name)
}

pub async fn upload(State(state): State<AppState>, jar: CookieJar, mut mp: Multipart) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !can_upload(&user.role) {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    let (mut csrf, mut alt, mut file, mut orig) = (String::new(), String::new(), None::<Vec<u8>>, String::new());
    loop {
        let field = match mp.next_field().await {
            Ok(Some(f)) => f,
            Ok(None) => break,
            Err(_) => return page(&state, jar, StatusCode::BAD_REQUEST, Some("Unggahan tidak valid atau terlalu besar.".into())).await,
        };
        match field.name().unwrap_or_default() {
            "csrf" => csrf = field.text().await.unwrap_or_default(),
            "alt" => alt = field.text().await.unwrap_or_default(),
            "file" => {
                orig = field.file_name().unwrap_or_default().chars().take(200).collect();
                match field.bytes().await {
                    Ok(b) if b.len() <= MAX_BYTES => file = Some(b.to_vec()),
                    _ => return page(&state, jar, StatusCode::PAYLOAD_TOO_LARGE, Some("Berkas melebihi 10 MB.".into())).await,
                }
            }
            _ => {}
        }
        // Token CSRF harus tiba sebelum berkas; hentikan dini bila salah.
        if file.is_none() && !csrf.is_empty() && !csrf_ok(&jar, &csrf) {
            return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
        }
    }
    if !csrf_ok(&jar, &csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    let Some(bytes) = file else {
        return page(&state, jar, StatusCode::UNPROCESSABLE_ENTITY, Some("Pilih berkas gambar.".into())).await;
    };
    let alt: String = alt.trim().chars().take(200).collect();
    match store(&state.pool, &state.uploads_dir, &orig, &alt, bytes).await {
        Ok(_) => Redirect::to("/admin/media").into_response(),
        Err(StoreError::Rejected(msg)) => page(&state, jar, StatusCode::UNPROCESSABLE_ENTITY, Some(msg)).await,
        Err(StoreError::Internal(e)) => server_error(e),
    }
}

pub(crate) fn mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "gif" => "image/gif",
        _ => "image/webp",
    }
}

pub(crate) fn valid_name(name: &str) -> Option<&str> {
    let (stem, ext) = name.split_once('.')?;
    let (base, suffix) = match stem.split_once("-w") {
        Some((b, w)) => (b, Some(w)),
        None => (stem, None),
    };
    let ok = base.len() == 24
        && base.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && suffix.is_none_or(|w| w == "480" || w == "1200")
        && matches!(ext, "png" | "jpg" | "gif" | "webp");
    ok.then_some(ext)
}

pub async fn serve(State(state): State<AppState>, Path(name): Path<String>) -> Response {
    let Some(ext) = valid_name(&name) else { return StatusCode::NOT_FOUND.into_response() };
    match tokio::fs::read(state.uploads_dir.join(&name)).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, HeaderValue::from_static(mime(ext))),
                (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable")),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub struct RemoveForm {
    csrf: String,
}

pub async fn remove(State(state): State<AppState>, jar: CookieJar, Path(id): Path<i64>, Form(f): Form<RemoveForm>) -> Response {
    let Some(user) = current_user(&state, &jar).await else { return Redirect::to("/login").into_response() };
    if !matches!(user.role.as_str(), "admin" | "editor") {
        return (StatusCode::FORBIDDEN, "Anda tidak punya izin.").into_response();
    }
    if !csrf_ok(&jar, &f.csrf) {
        return (StatusCode::FORBIDDEN, "Token CSRF tidak valid.").into_response();
    }
    let path: Option<String> = sqlx::query_scalar("SELECT path FROM media WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten();
    if let Some(p) = path {
        if valid_name(&p).is_some() {
            let _ = tokio::fs::remove_file(state.uploads_dir.join(&p)).await;
            for tw in THUMB_WIDTHS {
                let _ = tokio::fs::remove_file(state.uploads_dir.join(thumb_name(&p, tw))).await;
            }
        }
        if let Err(e) = sqlx::query("DELETE FROM media WHERE id = ?").bind(id).execute(&state.pool).await {
            return server_error(e);
        }
    }
    Redirect::to("/admin/media").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_validation() {
        assert!(valid_name("0123456789abcdef01234567.png").is_some());
        assert!(valid_name("0123456789abcdef01234567-w480.jpg").is_some());
        assert!(valid_name("0123456789abcdef01234567-w999.jpg").is_none());
        assert!(valid_name("../etc/passwd").is_none());
        assert!(valid_name("0123456789abcdef01234567.php").is_none());
        assert!(valid_name("0123456789ABCDEF01234567.png").is_none());
    }

    #[test]
    fn rejects_non_images() {
        assert!(process_image(b"<?php echo 1; ?>").is_err());
        assert!(process_image(b"GIF89a").is_err());
    }

    #[test]
    fn makes_thumbnails_and_strips_to_png() {
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(1300, 50, image::Rgb([1, 2, 3])))
            .write_to(&mut std::io::Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let p = process_image(&png).unwrap();
        assert_eq!((p.ext, p.width, p.height), ("png", 1300, 50));
        assert_eq!(p.thumbs.iter().map(|t| t.0).collect::<Vec<_>>(), vec![480, 1200]);
        let small = process_image(&{
            let mut b = Vec::new();
            image::DynamicImage::ImageRgb8(image::RgbImage::new(100, 100)).write_to(&mut std::io::Cursor::new(&mut b), ImageFormat::Png).unwrap();
            b
        })
        .unwrap();
        assert!(small.thumbs.is_empty(), "gambar kecil tidak perlu thumbnail");
    }
}
