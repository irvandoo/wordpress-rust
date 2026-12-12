# CMS Rust (folder `rust/`)

Penulisan ulang yang terinspirasi WordPress, dalam Rust. Tidak kompatibel dengan plugin/tema PHP; konten lama diimpor lewat WP REST/WXR (belum dibuat).

## Stack saat ini
Axum 0.8, Askama 0.14, SQLx 0.8 + SQLite (WAL), Argon2id, sesi sendiri (token acak, hash SHA-256 di DB), CSRF double-submit cookie, pulldown-cmark + ammonia (Markdown disanitasi).

## Status
| Fitur | Status |
|---|---|
| Skema DB + migrasi (`crates/db/migrations`) | Selesai |
| Installer web `/install` dan CLI `web install` | Selesai |
| Login/logout, sesi 14 hari, cookie HttpOnly + SameSite=Strict, pembatas login | Selesai |
| CRUD post dan halaman (Markdown disanitasi, draf/terbit), peran admin/editor/author | Selesai |
| Kategori dan tag (arsip `/category/{slug}`, `/tag/{slug}`) | Selesai |
| Pencarian `/search?q=` (LIKE dengan escape wildcard) | Selesai |
| Komentar: honeypot, batas kecepatan, moderasi di `/admin/comments`, teks di-escape | Selesai |
| Media: validasi isi gambar, metadata dibuang, penyajian aman `/uploads/{nama}` | Selesai |
| SEO: canonical, meta, Open Graph, JSON-LD, sitemap, robots, RSS | Selesai |
| Redirect 301 otomatis saat slug berubah dan saat impor WordPress | Selesai |
| API JSON `/api/v1/*` (GET publik) + OpenAPI `/api/v1/openapi.json` (CORS GET) | Selesai |
| Impor WordPress: `web import-wp <url> [--limit N] [--no-media]` dan `web import-wxr <file>`; membawa komentar disetujui dan mengunduh gambar situs sumber | Selesai; REST diuji ke situs WordPress nyata (5 item) |
| Thumbnail 480/1200 px untuk PNG/JPEG (otomatis pada unggahan dan impor) | Selesai |
| Pembatas kecepatan per-IP (login, install, komentar, API), sandi lemah ditolak, timeout 30 dtk, HSTS di HTTPS, pembersihan sesi per jam | Selesai |
| Pembersihan shortcode/page builder saat impor | Selesai |
| API tulis (POST/PUT/DELETE) dengan token Bearer, dikelola di `/admin/tokens` (token disimpan sebagai hash) | Selesai |
| Tampilan publik memakai token desain Ipsum (palet, mode gelap otomatis, tanpa font eksternal) | Selesai |
| Dockerfile (non-root, volume `data/`) dan GitHub Actions (tes, clippy, cargo-audit) | CI hijau; build Docker belum berhasil diverifikasi (engine Docker berhenti saat kompilasi) |
| WebP/AVIF lossy | Belum (crate `image` hanya menulis WebP lossless; AVIF lambat, perlu antrean latar) |

## Cara kerja installer
Sebelum terpasang, semua route kecuali `/install`, `/health`, dan CSS diarahkan ke `/install`. Pemasangan mengklaim baris `options.installed` di dalam transaksi, sehingga hanya satu permintaan yang berhasil; sesudahnya `/install` mengembalikan 403 dan GET mengarah ke `/login`.

## CLI
```
web serve                                         # default
CMS_ADMIN_PASSWORD=... web install --title T --login L --email E
web import-wp https://situs-lama.id               # via /wp-json/wp/v2
web import-wxr ekspor.xml                         # Alat > Ekspor di WordPress
```
Impor idempoten (slug yang sudah ada dilewati), mempertahankan slug, tanggal, kategori/tag, dan membuat redirect 301 dari path lama (mis. `/2020/05/judul`) ke `/judul`. Konten HTML disimpan apa adanya lalu disanitasi saat dirender.

## Docker
```
cd rust
docker build -t cms-rust .
docker run -p 3000:3000 -v cms-data:/home/cms/data -e SITE_URL=https://situs-anda.id -e COOKIE_SECURE=1 cms-rust
```
Image belum pernah saya build di mesin ini (Docker tidak dipakai di sini), jadi periksa saat pertama kali dijalankan.

## API tulis
```
curl -X POST $SITE/api/v1/posts -H "Authorization: Bearer cms_..." -H "Content-Type: application/json" \
  -d '{"title":"Judul","content_markdown":"isi","status":"published","categories":["Dev"],"tags":["rust"]}'
```
`PUT`/`DELETE` ke `/api/v1/posts/{id}`; halaman lewat `/api/v1/pages`. Hak akses mengikuti peran pemilik token. Tidak ada pembatas kecepatan di API; pasang di proxy.

## Menjalankan
```
cd rust
cargo run -p web          # http://127.0.0.1:3000/install
cargo test --workspace
```
Env: `TRUST_PROXY=1` (percayai `X-Forwarded-For` dari satu reverse proxy; jangan aktifkan bila server terbuka langsung), `UPLOADS_DIR` (default `data/uploads`), `SITE_URL` (dipakai canonical, sitemap, RSS), `DATABASE_URL` (default `sqlite://data/cms.db`), `BIND_ADDR`, `COOKIE_SECURE=1` di belakang HTTPS. Folder `data/` dan `target/` tidak masuk git.

## Toolchain lokal
Rust terpasang di `D:\installed\dev\rust` tanpa mengubah PATH. Set `CARGO_HOME=D:/installed/dev/rust/cargo` dan `RUSTUP_HOME=D:/installed/dev/rust/rustup`, lalu jalankan `$CARGO_HOME/bin/cargo`.

## Keterbatasan
- Pembatas kecepatan ada dalam memori dan hilang saat restart; untuk beberapa instance gunakan pembatas di proxy.
- Gambar impor hanya diunduh dari host yang sama dengan situs sumber (gambar di CDN lain tetap menunjuk ke URL aslinya).
- Komentar hasil impor tidak punya email (REST WordPress tidak membukanya).
- Pasang di belakang HTTPS dan set `COOKIE_SECURE=1`.
