//! Situs publik: beranda, halaman tunggal, redirect 301, RSS, sitemap, dan robots.txt.

use crate::pages::{escape, html, server_error};
use crate::{AppState, content};
use askama::Template;
use axum::{
    extract::{Query, State},
    http::{HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;

const PAGE_SIZE: i64 = 10;
const PUBLISHED: &str = "status = 'published' AND published_at <= strftime('%Y-%m-%dT%H:%M:%fZ','now')";

pub struct NavItem {
    title: String,
    slug: String,
}

pub struct Site {
    title: String,
    nav: Vec<NavItem>,
}

async fn site(state: &AppState) -> Result<Site, sqlx::Error> {
    let title = crate::pages::site_title(state).await;
    let nav: Vec<(String, String)> = sqlx::query_as(&format!(
        "SELECT title, slug FROM posts WHERE kind = 'page' AND {PUBLISHED} ORDER BY title LIMIT 12"
    ))
    .fetch_all(&state.pool)
    .await?;
    Ok(Site { title, nav: nav.into_iter().map(|(title, slug)| NavItem { title, slug }).collect() })
}

pub struct PostItem {
    title: String,
    slug: String,
    date: String,
    excerpt: String,
}

#[derive(Template)]
#[template(path = "home.html")]
struct HomePage {
    site: Site,
    posts: Vec<PostItem>,
    prev: Option<i64>,
    next: Option<i64>,
    canonical: String,
}

#[derive(Template)]
#[template(path = "single.html")]
struct SinglePage {
    site: Site,
    title: String,
    body_html: String,
    date: String,
    is_post: bool,
    description: String,
    canonical: String,
    json_ld: String,
}

#[derive(Template)]
#[template(path = "not_found.html")]
struct NotFoundPage {
    site: Site,
}

#[derive(Deserialize)]
pub struct PageQuery {
    page: Option<i64>,
}

fn day(iso: &str) -> String {
    iso.chars().take(10).collect()
}

pub async fn home(State(state): State<AppState>, Query(q): Query<PageQuery>) -> Response {
    let page = q.page.unwrap_or(1).clamp(1, 10_000);
    let rows: Vec<(String, String, String, String)> = match sqlx::query_as(&format!(
        "SELECT title, slug, published_at, body_md FROM posts WHERE kind = 'post' AND {PUBLISHED}
         ORDER BY published_at DESC LIMIT ? OFFSET ?"
    ))
    .bind(PAGE_SIZE + 1)
    .bind((page - 1) * PAGE_SIZE)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let has_next = rows.len() as i64 > PAGE_SIZE;
    let posts = rows
        .into_iter()
        .take(PAGE_SIZE as usize)
        .map(|(title, slug, date, md)| PostItem { title, slug, date: day(&date), excerpt: content::excerpt(&md, 220) })
        .collect();
    let site = match site(&state).await {
        Ok(s) => s,
        Err(e) => return server_error(e),
    };
    let canonical = if page == 1 { format!("{}/", state.site_url) } else { format!("{}/?page={page}", state.site_url) };
    html(HomePage {
        site,
        posts,
        prev: (page > 1).then_some(page - 1),
        next: has_next.then_some(page + 1),
        canonical,
    })
}

/// Fallback: slug post/halaman terbit, lalu redirect 301, selain itu 404.
pub async fn fallback(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = format!("/{}", uri.path().trim_matches('/'));
    let slug = path.trim_start_matches('/');

    if !slug.is_empty() && !slug.contains('/') {
        let row: Option<(String, String, String, String, String, String)> = match sqlx::query_as(&format!(
            "SELECT kind, title, body_html, body_md, published_at, updated_at FROM posts WHERE slug = ? AND {PUBLISHED}"
        ))
        .bind(slug)
        .fetch_optional(&state.pool)
        .await
        {
            Ok(r) => r,
            Err(e) => return server_error(e),
        };
        if let Some((kind, title, body_html, body_md, published, updated)) = row {
            let site = match site(&state).await {
                Ok(s) => s,
                Err(e) => return server_error(e),
            };
            let is_post = kind == "post";
            let description = content::excerpt(&body_md, 160);
            let canonical = format!("{}/{slug}", state.site_url);
            let json_ld = if is_post {
                let v = serde_json::json!({
                    "@context": "https://schema.org",
                    "@type": "BlogPosting",
                    "headline": title,
                    "description": description,
                    "datePublished": published,
                    "dateModified": updated,
                    "mainEntityOfPage": canonical,
                });
                // Cegah penutupan </script> lewat konten.
                v.to_string().replace('<', "\\u003c")
            } else {
                String::new()
            };
            return html(SinglePage {
                site,
                title,
                body_html,
                date: if is_post { day(&published) } else { String::new() },
                is_post,
                description,
                canonical,
                json_ld,
            });
        }
    }

    // Redirect internal (menjaga SEO setelah migrasi atau perubahan slug).
    if let Ok(Some((to, status))) =
        sqlx::query_as::<_, (String, i64)>("SELECT to_path, status FROM redirects WHERE from_path = ?")
            .bind(&path)
            .fetch_optional(&state.pool)
            .await
    {
        if to.starts_with('/') && !to.starts_with("//") && !to.contains(['\r', '\n']) {
            let code = if status == 302 { StatusCode::FOUND } else { StatusCode::MOVED_PERMANENTLY };
            if let Ok(loc) = HeaderValue::from_str(&to) {
                return (code, [(header::LOCATION, loc)]).into_response();
            }
        }
    }

    match site(&state).await {
        Ok(site) => {
            let mut res = html(NotFoundPage { site });
            *res.status_mut() = StatusCode::NOT_FOUND;
            res
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn robots(State(state): State<AppState>) -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        format!("User-agent: *\nDisallow: /admin\nDisallow: /login\n\nSitemap: {}/sitemap.xml\n", state.site_url),
    )
}

pub async fn sitemap(State(state): State<AppState>) -> Response {
    let rows: Vec<(String, String)> = match sqlx::query_as(&format!(
        "SELECT slug, updated_at FROM posts WHERE {PUBLISHED} ORDER BY published_at DESC LIMIT 50000"
    ))
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let base = escape(&state.site_url);
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    xml.push_str(&format!("<url><loc>{base}/</loc></url>\n"));
    for (slug, updated) in rows {
        xml.push_str(&format!("<url><loc>{base}/{}</loc><lastmod>{}</lastmod></url>\n", escape(&slug), escape(&updated)));
    }
    xml.push_str("</urlset>\n");
    ([(header::CONTENT_TYPE, "application/xml; charset=utf-8")], xml).into_response()
}

fn rfc2822(iso: &str) -> String {
    use time::{OffsetDateTime, format_description::well_known::{Rfc2822, Rfc3339}};
    OffsetDateTime::parse(iso, &Rfc3339).ok().and_then(|d| d.format(&Rfc2822).ok()).unwrap_or_default()
}

pub async fn feed(State(state): State<AppState>) -> Response {
    let rows: Vec<(String, String, String, String)> = match sqlx::query_as(&format!(
        "SELECT title, slug, published_at, body_md FROM posts WHERE kind = 'post' AND {PUBLISHED}
         ORDER BY published_at DESC LIMIT 20"
    ))
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return server_error(e),
    };
    let base = escape(&state.site_url);
    let title = escape(&crate::pages::site_title(&state).await);
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\"><channel><title>{title}</title><link>{base}/</link><description>{title}</description>\n"
    );
    for (t, slug, published, md) in rows {
        xml.push_str(&format!(
            "<item><title>{}</title><link>{base}/{s}</link><guid>{base}/{s}</guid><pubDate>{}</pubDate><description>{}</description></item>\n",
            escape(&t),
            rfc2822(&published),
            escape(&content::excerpt(&md, 300)),
            s = escape(&slug),
        ));
    }
    xml.push_str("</channel></rss>\n");
    ([(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")], xml).into_response()
}
