# CMS Rust (folder `rust/`)

Penulisan ulang yang terinspirasi WordPress, dalam Rust. Tidak kompatibel dengan plugin/tema PHP; konten lama diimpor lewat WP REST/WXR (belum dibuat).

## Stack saat ini
Axum 0.8, Askama 0.14, SQLx 0.8 + SQLite (WAL), Argon2id, sesi sendiri (token acak, hash SHA-256 di DB), CSRF double-submit cookie, pulldown-cmark + ammonia (Markdown disanitasi).

## Status
| Fitur | Status |
|---|---|
| Skema DB + migrasi (`crates/db/migrations`) | Selesai |
| Installer `/install` (judul, admin, email, kata sandi >= 12) | Selesai |
| Login/logout, sesi 14 hari, cookie HttpOnly + SameSite=Strict | Selesai |
| Pembatas login (5 gagal/15 menit per nama pengguna, dalam memori) | Selesai |
| Header keamanan (CSP, nosniff, DENY frame, no-store) | Selesai |
| Dasbor `/admin`, CRUD post dan halaman (editor Markdown, draf/terbit) | Selesai |
| Peran: admin/editor semua; author hanya post miliknya; subscriber ditolak | Selesai |
| Situs publik: beranda berpaginasi, post, halaman, menu halaman, 404 | Selesai |
| SEO: canonical, meta description, Open Graph, JSON-LD BlogPosting, sitemap.xml, robots.txt, RSS | Selesai |
| Redirect 301 otomatis saat slug berubah (tabel `redirects`) | Selesai |
| Kategori/tag, komentar, media (unggah, WebP/AVIF), pencarian | Belum |
| REST API + OpenAPI, impor WordPress (REST/WXR) | Belum |
| Pembersihan shortcode saat impor, CLI `install` | Belum |

## Cara kerja installer
Sebelum terpasang, semua route kecuali `/install`, `/health`, dan CSS diarahkan ke `/install`. Pemasangan mengklaim baris `options.installed` di dalam transaksi, sehingga hanya satu permintaan yang berhasil; sesudahnya `/install` mengembalikan 403 dan GET mengarah ke `/login`.

## Menjalankan
```
cd rust
cargo run -p web          # http://127.0.0.1:3000/install
cargo test --workspace
```
Env: `SITE_URL` (dipakai canonical, sitemap, RSS), `DATABASE_URL` (default `sqlite://data/cms.db`), `BIND_ADDR`, `COOKIE_SECURE=1` di belakang HTTPS. Folder `data/` dan `target/` tidak masuk git.

## Toolchain lokal
Rust terpasang di `D:\installed\dev\rust` tanpa mengubah PATH. Set `CARGO_HOME=D:/installed/dev/rust/cargo` dan `RUSTUP_HOME=D:/installed/dev/rust/rustup`, lalu jalankan `$CARGO_HOME/bin/cargo`.

## Keterbatasan
Pembatas login hanya per nama pengguna dan hilang saat restart; untuk produksi tambahkan pembatas per-IP di reverse proxy. Pasang di belakang HTTPS dan set `COOKIE_SECURE=1`.
