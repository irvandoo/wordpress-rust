//! Pengolahan konten: slug, Markdown -> HTML aman, dan kutipan.

use pulldown_cmark::{Options, Parser, html};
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
/// Dihitung dari HTML yang sudah disanitasi sehingga HTML mentah (hasil impor) ikut benar.
pub fn excerpt(md: &str, max: usize) -> String {
    let html = render_markdown(md);
    let text = ammonia::Builder::empty().clean(&html).to_string();
    let text = decode_entities(&text);
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() <= max {
        collapsed
    } else {
        let cut: String = collapsed.chars().take(max).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Mengurai entitas HTML umum pada judul (mis. `&#8217;`, `&amp;`).
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(end) = tail.find(';').filter(|e| *e <= 10) {
            let ent = &tail[1..end];
            let decoded = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => ent
                    .strip_prefix('#')
                    .and_then(|n| {
                        n.strip_prefix(['x', 'X']).map_or_else(|| n.parse::<u32>().ok(), |h| u32::from_str_radix(h, 16).ok())
                    })
                    .and_then(char::from_u32),
            };
            if let Some(c) = decoded {
                out.push(c);
                rest = &tail[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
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
    fn excerpt_handles_raw_html_and_entities() {
        assert_eq!(excerpt("<p>Isi &amp; <b>pertama</b><script>x()</script></p>", 100), "Isi & pertama");
    }

    #[test]
    fn excerpt_truncates_and_strips() {
        let e = excerpt("# A\n\n**tebal** dan `kode`", 100);
        assert_eq!(e, "A tebal dan kode");
        assert!(excerpt(&"kata ".repeat(100), 20).ends_with('…'));
    }
}
