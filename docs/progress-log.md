# Log progres pengerjaan

Catatan kronologis pekerjaan pada repositori ini (2026-12-12). Format tiap entri: apa yang dikerjakan, hasil verifikasi, dan keputusan penting. Entri baru ditambahkan di bagian bawah.

## Ringkasan status (checkpoint)
| Area | Status |
|---|---|
| Basis WordPress 7.2 | Asli (4.127 file cocok dengan checksum resmi), tidak dimodifikasi |
| CMS Rust (`rust/`) | Berfungsi: installer, auth, konten, SEO, komentar, media, API, impor WP |
| Tes otomatis | 32 lulus (`cargo test --workspace --locked`) |
| CI GitHub Actions | Hijau pada commit `8e87719` |
| Docker | Dockerfile ada; build belum terverifikasi (engine berhenti saat kompilasi) |
| Terbuka | WebP/AVIF lossy, verifikasi Docker, tata letak Ipsum lebih lengkap, impor ke situs WP milik sendiri |

## Kronologi
1. **Deepscan dan dokumentasi.** Pemindaian struktur, versi, tema, plugin; verifikasi checksum core; dokumentasi awal di `docs/` (fitur, stack, arsitektur, instalasi, keamanan, log).
2. **Dokumen tambahan.** `environment`, `decisions`, `customizations`, `inventory`, `runbook`, `troubleshooting`, `glossary`, `contributing`, `roadmap`, `seo-performance`; kolom log diperkaya. Temuan: Node 24.16.0 di bawah syarat tema Ipsum (E-006).
3. **Repositori publik.** `irvandoo/wordpress-rust`, `.gitignore` menjaga `wp-config.php`, unggahan, log, dan dump SQL; commit atas nama Irvando dengan email noreply GitHub.
4. **Keputusan arah.** Konversi diputuskan sebagai CMS Rust baru (bukan port 1:1). Basis data: SQLite WAL + SQLx (dipilih atas PostgreSQL); lihat `decisions.md`.
5. **Installer dan auth.** `/install` sekali pakai (klaim atomik), Argon2id, sesi ber-hash, CSRF double-submit, pembatas login, header keamanan.
6. **Konten dan situs publik.** CRUD post/halaman Markdown (disanitasi `ammonia`), peran, beranda berpaginasi, canonical/Open Graph/JSON-LD, sitemap, robots, RSS, redirect 301 saat slug berubah.
7. **Taksonomi, pencarian, komentar, media.** Kategori/tag, pencarian dengan escape wildcard, komentar bermoderasi (honeypot), unggahan gambar tervalidasi.
8. **API dan impor.** API JSON + OpenAPI, impor WordPress (REST dan WXR), pembersihan shortcode, CLI `install`/`import-*`.
9. **API tulis, tema, Docker, CI.** Token Bearer (hash), tampilan berbasis token Ipsum dengan mode gelap, Dockerfile, workflow Actions.
10. **Hardening.** Pembatas per-IP dan API, deteksi IP dengan `TRUST_PROXY`, sandi lemah ditolak, timeout, HSTS, pembersihan sesi.
11. **Impor lanjutan.** Komentar dan gambar dari situs sumber (host sama saja), thumbnail 480/1200 px.
12. **Verifikasi.** Impor nyata dari `wordpress.org/news` (5 item) benar dan idempoten. CI sempat gagal karena `*.sql` di `.gitignore` menyembunyikan migrasi (E-007); diperbaiki dan dibuktikan dengan clone bersih. Build Docker terputus karena engine berhenti (E-008).

## Perintah yang dipakai berulang
```
# Rust terpasang di D:\installed\dev\rust (PATH tidak diubah)
export CARGO_HOME=D:/installed/dev/rust/cargo RUSTUP_HOME=D:/installed/dev/rust/rustup
$CARGO_HOME/bin/cargo test --workspace --locked
$CARGO_HOME/bin/cargo run -p web            # http://127.0.0.1:3000/install
```

## Pelajaran
- Selalu uji build dari clone bersih sebelum push (menangkap berkas yang terabaikan `.gitignore`).
- `sqlx::migrate!` perlu `build.rs` dengan `rerun-if-changed=migrations` agar migrasi baru terdeteksi.
- Token akses tidak pernah ditulis ke berkas atau `.git/config`; dipakai sesaat lewat header untuk push.

## Langkah berikutnya
1. Ulangi `docker build -t cms-rust ./rust` saat memori cukup.
2. Coba `web import-wp` ke situs WordPress sendiri (mulai dengan `--limit 5`).
3. WebP/AVIF lossy dengan antrean latar.
4. Port tata letak Ipsum yang lebih lengkap sebagai tema publik.
