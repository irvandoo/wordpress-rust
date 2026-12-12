//! Pengolahan konten: slug, Markdown -> HTML aman, dan kutipan.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use sqlx::SqlitePool;

/// Slug yang tidak boleh dipakai karena bentrok dengan route aplikasi.
const RESERVED: &[&str] = &[
    "admin", "login", "logout", "install", "health", "static", "feed.xml", "sitemap.xml", "robots.txt", "api",
    "category", "tag", "search", "uploads", "comment", "media",
];

/// Mengubah teks menjadi slug ASCII huruf kecil dengan tanda hubung.
pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in input.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    let s = out.trim_matches('-').to_string();
    s.chars().take(80).collect::<String>().trim_matches('-').to_string()
}

/// Markdown -> HTML, lalu disanitasi dengan ammonia (HTML mentah berbahaya dibuang).
pub fn render_markdown(md: &str) -> String {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_FOOTNOTES);
    let mut raw = String::new();
    html::push_html(&mut raw, Parser::new_ext(md, opts));
    ammonia::clean(&raw)
}

/// Kutipan teks polos (tanpa markup) untuk daftar, meta description, dan RSS.
pub fn excerpt(md: &str, max: usize) -> String {
    let mut text = String::new();
    for ev in Parser::new(md) {
        match ev {
            Event::Text(t) | Event::Code(t) => {
                text.push_str(&t);
                text.push(' ');
            }
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => text.push(' '),
            Event::Start(Tag::CodeBlock(_)) => {}
            _ => {}
        }
        if text.chars().count() > max * 2 {
            break;
        }
    }
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        collapsed
    } else {
        let cut: String = collapsed.chars().take(max).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Slug unik per jenis konten; menambah -2, -3, ... bila bentrok.
pub async fn unique_slug(
    pool: &SqlitePool,
    kind: &str,
    wanted: &str,
    exclude_id: Option<i64>,
) -> Result<String, sqlx::Error> {
    let mut base = slugify(wanted);
    if base.is_empty() {
        base = "tanpa-judul".into();
    }
    let mut n = 1;
    loop {
        let candidate = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let taken = RESERVED.contains(&candidate.as_str())
            || sqlx::query_scalar::<_, i64>("SELECT count(*) FROM posts WHERE kind = ? AND slug = ? AND id != ?")
                .bind(kind)
                .bind(&candidate)
                .bind(exclude_id.unwrap_or(-1))
                .fetch_one(pool)
                .await?
                > 0;
        // Slug yang sama antara post dan halaman akan ambigu di URL publik, jadi cek lintas jenis.
        let other = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM posts WHERE slug = ? AND id != ?")
            .bind(&candidate)
            .bind(exclude_id.unwrap_or(-1))
            .fetch_one(pool)
            .await?
            > 0;
        if !taken && !other {
            return Ok(candidate);
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_basic() {
        assert_eq!(slugify("Halo, Dunia!  2026"), "halo-dunia-2026");
        assert_eq!(slugify("---"), "");
        assert_eq!(slugify("Café Ünïcode"), "caf-n-code");
    }

    #[test]
    fn markdown_is_sanitized() {
        let html = render_markdown("# Judul\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1))");
        assert!(html.contains("<h1>Judul</h1>"));
        assert!(!html.contains("<script"));
        assert!(!html.contains("javascript:"));
    }

    #[test]
    fn excerpt_truncates_and_strips() {
        let e = excerpt("# A\n\n**tebal** dan `kode`", 100);
        assert_eq!(e, "A tebal dan kode");
        assert!(excerpt(&"kata ".repeat(100), 20).ends_with('…'));
    }
}
