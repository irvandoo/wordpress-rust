//! Impor dari WordPress: WP REST API dan berkas ekspor WXR.

use crate::{content, terms};
use anyhow::{Context, Result, bail};
use quick_xml::{Reader, events::Event};
use serde_json::Value;
use sqlx::SqlitePool;
use std::collections::HashMap;

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ImportItem {
    pub kind: String,   // "post" | "page"
    pub slug: String,
    pub title: String,
    pub html: String,
    pub published: bool,
    pub date: Option<String>, // ISO 8601 UTC, mis. 2020-05-01T10:00:00.000Z
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub old_path: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub created: usize,
    pub skipped: usize,
    pub redirects: usize,
}

/// Membuang shortcode WordPress/page builder (`[vc_row]`, `[/vc_row]`, `[gallery ids=".."]`),
/// mempertahankan isi di antaranya. Tautan Markdown `[teks](url)` dibiarkan.
pub fn strip_shortcodes(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'[' {
            let mut j = i + 1;
            if j < b.len() && b[j] == b'/' {
                j += 1;
            }
            let name_start = j;
            while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'-') {
                j += 1;
            }
            if j > name_start && b[name_start].is_ascii_alphabetic() {
                // cari "]" tanpa melewati "[" atau baris baru
                let mut k = j;
                while k < b.len() && b[k] != b']' && b[k] != b'[' && b[k] != b'\n' {
                    k += 1;
                }
                if k < b.len() && b[k] == b']' && b.get(k + 1) != Some(&b'(') {
                    i = k + 1;
                    continue;
                }
            }
        }
        // salin satu karakter UTF-8 utuh
        let ch_len = utf8_len(b[i]);
        out.push_str(&s[i..i + ch_len]);
        i += ch_len;
    }
    out
}

fn utf8_len(first: u8) -> usize {
    match first {
        0..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

pub use crate::content::decode_entities;

fn old_path(link: &str) -> Option<String> {
    let after = link.split_once("://")?.1;
    let path = after.find('/').map(|i| &after[i..]).unwrap_or("/");
    let path = path.split(['?', '#']).next().unwrap_or("/");
    let trimmed = format!("/{}", path.trim_matches('/'));
    (trimmed != "/").then_some(trimmed)
}

fn iso(date: &str) -> Option<String> {
    let d = date.trim();
    if d.starts_with("0000") || d.len() < 19 {
        return None;
    }
    let d = d.replace(' ', "T");
    Some(format!("{}.000Z", &d[..19]))
}

// ---------- WP REST ----------

/// Mengubah satu halaman respons `/wp-json/wp/v2/{posts|pages}` menjadi item.
pub fn from_wp_rest(
    list: &Value,
    kind: &str,
    cats: &HashMap<i64, String>,
    tags: &HashMap<i64, String>,
) -> Vec<ImportItem> {
    let names = |v: &Value, map: &HashMap<i64, String>| -> Vec<String> {
        v.as_array()
            .map(|a| a.iter().filter_map(|id| id.as_i64().and_then(|i| map.get(&i).cloned())).collect())
            .unwrap_or_default()
    };
    list.as_array()
        .map(|a| a.iter().filter_map(|p| {
            let status = p["status"].as_str().unwrap_or("publish");
            if !matches!(status, "publish" | "draft" | "pending" | "private" | "future") {
                return None;
            }
            Some(ImportItem {
                kind: kind.into(),
                slug: p["slug"].as_str().unwrap_or_default().into(),
                title: decode_entities(p["title"]["rendered"].as_str().unwrap_or_default()),
                html: strip_shortcodes(p["content"]["rendered"].as_str().unwrap_or_default()),
                published: status == "publish",
                date: p["date_gmt"].as_str().and_then(iso),
                categories: names(&p["categories"], cats),
                tags: names(&p["tags"], tags),
                old_path: p["link"].as_str().and_then(old_path),
            })
        }).collect())
        .unwrap_or_default()
}

async fn get_json(client: &reqwest::Client, url: &str) -> Result<Option<Value>> {
    let res = client.get(url).send().await.with_context(|| format!("gagal mengambil {url}"))?;
    // WordPress membalas 400 saat nomor halaman melewati batas.
    if res.status() == reqwest::StatusCode::BAD_REQUEST || res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    Ok(Some(res.error_for_status()?.json().await?))
}

async fn term_map(client: &reqwest::Client, base: &str, what: &str) -> HashMap<i64, String> {
    let mut map = HashMap::new();
    for page in 1..=50 {
        let url = format!("{base}/wp-json/wp/v2/{what}?per_page=100&page={page}&_fields=id,name");
        let Ok(Some(Value::Array(items))) = get_json(client, &url).await else { break };
        if items.is_empty() {
            break;
        }
        for t in items {
            if let (Some(id), Some(name)) = (t["id"].as_i64(), t["name"].as_str()) {
                map.insert(id, decode_entities(name));
            }
        }
    }
    map
}

/// Mengambil seluruh post dan halaman dari situs WordPress lewat REST API publik.
pub async fn fetch_wp(base_url: &str) -> Result<Vec<ImportItem>> {
    let base = base_url.trim_end_matches('/');
    if !(base.starts_with("https://") || base.starts_with("http://")) {
        bail!("URL harus diawali http:// atau https://");
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("cms-importer/0.1")
        .build()?;
    let cats = term_map(&client, base, "categories").await;
    let tags = term_map(&client, base, "tags").await;
    let mut items = Vec::new();
    for (endpoint, kind) in [("posts", "post"), ("pages", "page")] {
        for page in 1..=500 {
            let url = format!(
                "{base}/wp-json/wp/v2/{endpoint}?per_page=100&page={page}&status=publish&_fields=slug,title,content,date_gmt,status,link,categories,tags"
            );
            let Some(v) = get_json(&client, &url).await? else {
                if page == 1 {
                    bail!("REST API WordPress tidak tersedia di {base} (coba impor berkas WXR)");
                }
                break;
            };
            let batch = from_wp_rest(&v, kind, &cats, &tags);
            if batch.is_empty() {
                break;
            }
            items.extend(batch);
        }
    }
    Ok(items)
}

// ---------- WXR ----------

pub fn parse_wxr(xml: &str) -> Result<Vec<ImportItem>> {
    let mut reader = Reader::from_str(xml);
    let mut items = Vec::new();
    let mut cur: Option<ImportItem> = None;
    let mut status = String::new();
    let mut post_type = String::new();
    let mut tag_name = String::new();
    let mut cat_domain = String::new();
    let mut text = String::new();
    loop {
        match reader.read_event().context("XML tidak valid")? {
            Event::Start(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "item" {
                    cur = Some(ImportItem::default());
                    status.clear();
                    post_type.clear();
                } else if cur.is_some() {
                    if name == "category" {
                        cat_domain = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.as_ref() == b"domain")
                            .map(|a| String::from_utf8_lossy(&a.value).into_owned())
                            .unwrap_or_default();
                    }
                    tag_name = name;
                    text.clear();
                }
            }
            Event::Text(t) if cur.is_some() => text.push_str(&t.unescape().unwrap_or_default()),
            Event::CData(c) if cur.is_some() => text.push_str(&String::from_utf8_lossy(&c.into_inner())),
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if name == "item" {
                    if let Some(mut it) = cur.take() {
                        let ok_type = matches!(post_type.as_str(), "post" | "page");
                        let ok_status = matches!(status.as_str(), "publish" | "draft" | "pending" | "private" | "future");
                        if ok_type && ok_status {
                            it.kind = post_type.clone();
                            it.published = status == "publish";
                            it.html = strip_shortcodes(&it.html);
                            items.push(it);
                        }
                    }
                } else if let Some(it) = cur.as_mut() {
                    if name == tag_name {
                        let v = text.trim().to_string();
                        match name.as_str() {
                            "title" => it.title = decode_entities(&v),
                            "link" => it.old_path = old_path(&v),
                            "content:encoded" => it.html = text.clone(),
                            "wp:post_name" => it.slug = v,
                            "wp:status" => status = v,
                            "wp:post_type" => post_type = v,
                            "wp:post_date_gmt" => it.date = iso(&v),
                            "category" if !v.is_empty() => {
                                let v = decode_entities(&v);
                                match cat_domain.as_str() {
                                    "category" => it.categories.push(v),
                                    "post_tag" => it.tags.push(v),
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(items)
}

// ---------- penyimpanan ----------

/// Memasukkan item ke database. Idempoten: slug yang sudah ada dilewati.
pub async fn run_import(pool: &SqlitePool, items: &[ImportItem], author_id: i64) -> Result<Report> {
    let mut report = Report::default();
    for it in items {
        let wanted = if it.slug.is_empty() { it.title.as_str() } else { it.slug.as_str() };
        let base = content::slugify(wanted);
        let exists: i64 = sqlx::query_scalar("SELECT count(*) FROM posts WHERE slug = ?")
            .bind(&base)
            .fetch_one(pool)
            .await?;
        if base.is_empty() || exists > 0 {
            report.skipped += 1;
            continue;
        }
        let slug = content::unique_slug(pool, &it.kind, wanted, None).await?;
        let res = sqlx::query(
            "INSERT INTO posts (kind, status, slug, title, body_md, body_html, author_id, published_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, CASE WHEN ? THEN COALESCE(?, strftime('%Y-%m-%dT%H:%M:%fZ','now')) END)",
        )
        .bind(&it.kind)
        .bind(if it.published { "published" } else { "draft" })
        .bind(&slug)
        .bind(if it.title.trim().is_empty() { "Tanpa judul" } else { it.title.trim() })
        .bind(&it.html)
        .bind(content::render_markdown(&it.html))
        .bind(author_id)
        .bind(it.published)
        .bind(&it.date)
        .execute(pool)
        .await?;
        let id = res.last_insert_rowid();
        if it.kind == "post" {
            terms::set_terms(pool, id, "category", &terms::parse_names(&it.categories.join(","))).await?;
            terms::set_terms(pool, id, "tag", &terms::parse_names(&it.tags.join(","))).await?;
        }
        if let Some(old) = &it.old_path {
            let new = format!("/{slug}");
            if *old != new && it.published {
                sqlx::query("INSERT OR IGNORE INTO redirects (from_path, to_path, status) VALUES (?, ?, 301)")
                    .bind(old)
                    .bind(&new)
                    .execute(pool)
                    .await?;
                report.redirects += 1;
            }
        }
        report.created += 1;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_shortcodes_keeps_content_and_links() {
        let s = "[vc_row][vc_column]Halo [b]dunia[/b][/vc_column][/vc_row] [gallery ids=\"1,2\"] lihat [tautan](https://x.id) dan [1] ok é";
        assert_eq!(strip_shortcodes(s), "Halo dunia  lihat [tautan](https://x.id) dan [1] ok é");
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(decode_entities("Ibu &amp; Anak &#8217;s &#x41; &bogus; &"), "Ibu & Anak ’s A &bogus; &");
    }

    #[test]
    fn path_and_date_helpers() {
        assert_eq!(old_path("https://blog.id/2020/05/halo/?x=1").as_deref(), Some("/2020/05/halo"));
        assert_eq!(old_path("https://blog.id/"), None);
        assert_eq!(iso("2020-05-01 10:00:00").as_deref(), Some("2020-05-01T10:00:00.000Z"));
        assert_eq!(iso("0000-00-00 00:00:00"), None);
    }

    const WXR: &str = r#"<?xml version="1.0"?><rss xmlns:wp="w" xmlns:content="c"><channel>
<item><title>Halo &amp; Dunia</title><link>https://blog.id/2020/05/halo-dunia/</link>
<content:encoded><![CDATA[[vc_row]<p>Isi <script>x()</script>pertama</p>[/vc_row]]]></content:encoded>
<wp:post_date_gmt><![CDATA[2020-05-01 10:00:00]]></wp:post_date_gmt><wp:post_name><![CDATA[halo-dunia]]></wp:post_name>
<wp:status><![CDATA[publish]]></wp:status><wp:post_type><![CDATA[post]]></wp:post_type>
<category domain="category" nicename="berita"><![CDATA[Berita]]></category><category domain="post_tag" nicename="rust"><![CDATA[Rust]]></category></item>
<item><title>Lampiran</title><wp:status>inherit</wp:status><wp:post_type>attachment</wp:post_type></item>
<item><title>Tentang</title><link>https://blog.id/tentang/</link><content:encoded><![CDATA[<p>Kami</p>]]></content:encoded>
<wp:post_name>tentang</wp:post_name><wp:status>draft</wp:status><wp:post_type>page</wp:post_type></item>
</channel></rss>"#;

    #[test]
    fn parses_wxr() {
        let items = parse_wxr(WXR).unwrap();
        assert_eq!(items.len(), 2, "lampiran dilewati");
        let a = &items[0];
        assert_eq!((a.kind.as_str(), a.slug.as_str(), a.title.as_str()), ("post", "halo-dunia", "Halo & Dunia"));
        assert!(a.published && a.categories == ["Berita"] && a.tags == ["Rust"]);
        assert!(!a.html.contains("[vc_row]") && a.html.contains("pertama"));
        assert_eq!(a.old_path.as_deref(), Some("/2020/05/halo-dunia"));
        assert_eq!(a.date.as_deref(), Some("2020-05-01T10:00:00.000Z"));
        assert!(!items[1].published && items[1].kind == "page");
    }

    #[test]
    fn parses_rest_json() {
        let v: Value = serde_json::from_str(
            r#"[{"slug":"p1","title":{"rendered":"Satu &#8211; Dua"},"content":{"rendered":"[caption]<p>x</p>[/caption]"},
                "date_gmt":"2021-02-03T04:05:06","status":"publish","link":"https://s.id/2021/02/p1/","categories":[3],"tags":[9]}]"#,
        )
        .unwrap();
        let items = from_wp_rest(&v, "post", &HashMap::from([(3, "Umum".to_string())]), &HashMap::from([(9, "Seru".to_string())]));
        assert_eq!(items[0].title, "Satu – Dua");
        assert_eq!(items[0].categories, ["Umum"]);
        assert_eq!(items[0].tags, ["Seru"]);
        assert_eq!(items[0].html, "<p>x</p>");
    }

    #[tokio::test]
    async fn import_is_idempotent_and_sanitized() {
        let pool = db::connect("sqlite::memory:").await.unwrap();
        sqlx::query("INSERT INTO users (login,email,password_hash,role) VALUES ('a','a@b.c','x','admin')")
            .execute(&pool).await.unwrap();
        let items = parse_wxr(WXR).unwrap();
        let r = run_import(&pool, &items, 1).await.unwrap();
        assert_eq!(r, Report { created: 2, skipped: 0, redirects: 1 });
        assert_eq!(run_import(&pool, &items, 1).await.unwrap(), Report { created: 0, skipped: 2, redirects: 0 });
        let html: String = sqlx::query_scalar("SELECT body_html FROM posts WHERE slug='halo-dunia'").fetch_one(&pool).await.unwrap();
        assert!(!html.contains("<script") && html.contains("pertama"));
        let to: String = sqlx::query_scalar("SELECT to_path FROM redirects WHERE from_path='/2020/05/halo-dunia'").fetch_one(&pool).await.unwrap();
        assert_eq!(to, "/halo-dunia");
        let status: String = sqlx::query_scalar("SELECT status FROM posts WHERE slug='tentang'").fetch_one(&pool).await.unwrap();
        assert_eq!(status, "draft");
        assert_eq!(terms::names_csv(&pool, 1, "tag").await, "Rust");
    }
}
