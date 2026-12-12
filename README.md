# wordpress-rust

Basis WordPress 7.2 (rilis resmi dari wordpress.org) untuk pengembangan lokal di Laragon, lengkap dengan dokumentasi proyek yang terstruktur di folder [`docs/`](docs/README.md).

> **Catatan:** repositori ini tidak berisi kode Rust. Nama "rust" hanyalah nama proyek. Core WordPress tidak dimodifikasi dan dilisensikan GPL-2.0-or-later (lihat [`license.txt`](license.txt)).

## Ringkasan

| Item | Detail |
|---|---|
| CMS | WordPress 7.2 (DB revision 64486) |
| PHP | minimum 7.4, ekstensi wajib `json` dan `hash` |
| Database | MySQL 5.5.5+ / MariaDB setara |
| Lingkungan | Laragon (Windows), Apache atau Nginx |
| Tema | Ipsum 1.0, Twenty Twenty-Five 1.6, Twenty Twenty-Four 1.7, Twenty Twenty-Three 1.8 |
| Plugin | Akismet 5.7.2, Hello Dolly |
| Keaslian core | 4.127 file cocok dengan checksum resmi api.wordpress.org |

## Fitur

- Editor blok dan Site Editor, pola blok, Font Library
- REST API, Interactivity API, HTML API, Abilities API, AI Client
- Multisite, WP-Cron, XML-RPC, Site Health, alat privasi
- Empat tema blok, termasuk Ipsum yang berfokus pada blog
- Akismet untuk anti-spam (REST, WP-CLI, Abilities)

Rincian ada di [docs/features.md](docs/features.md).

## CMS Rust (folder `rust/`)

Selain basis WordPress, repositori ini memuat CMS yang ditulis ulang dalam Rust (Axum, SQLx + SQLite, Askama): installer, login, post/halaman Markdown, kategori/tag, komentar bermoderasi, unggah media, SEO (sitemap, RSS, JSON-LD), API JSON (baca publik, tulis dengan token) dengan OpenAPI, Dockerfile dan CI, dan impor dari WordPress (REST atau WXR). Satu binary, tanpa server database terpisah.

```
cd rust
cargo run -p web            # http://127.0.0.1:3000/install
cargo test --workspace
```

Detail dan status fitur: [docs/rust-cms.md](docs/rust-cms.md).

## Struktur

```
wordpress-rust/
├─ wp-admin/        # layar admin
├─ wp-includes/     # library core
├─ wp-content/
│  ├─ plugins/      # akismet, hello.php
│  └─ themes/       # ipsum, twentytwentythree/four/five
├─ docs/            # dokumentasi proyek
└─ index.php, wp-*.php
```

Alur boot dan diagram: [docs/architecture.md](docs/architecture.md).

## Memulai

1. Clone ke folder web Laragon:
   ```
   git clone https://github.com/irvandoo/wordpress-rust.git
   ```
2. Buat database kosong (mis. `wordpress_rust`).
3. Buka situs di browser. WordPress mengarahkan ke `wp-admin/setup-config.php`, atau salin `wp-config-sample.php` ke `wp-config.php` dan isi kredensial serta salt dari https://api.wordpress.org/secret-key/1.1/salt/.
4. Selesaikan `wp-admin/install.php`.
5. Aktifkan tema di Tampilan > Tema.

`wp-config.php` sengaja masuk `.gitignore` agar kredensial tidak ikut ter-commit. Panduan lengkap: [docs/setup-and-install.md](docs/setup-and-install.md).

### Build CSS tema Ipsum (opsional)

```
cd wp-content/themes/ipsum
npm ci
npm run build
```

Butuh Node >= 24.18 dan npm >= 11.16.

## Dokumentasi

| Dokumen | Isi |
|---|---|
| [docs/README.md](docs/README.md) | Indeks dokumentasi |
| [docs/stack.md](docs/stack.md) | Stack dan versi |
| [docs/environment.md](docs/environment.md) | Lingkungan dan konfigurasi |
| [docs/security.md](docs/security.md) | Audit dan hardening |
| [docs/runbook.md](docs/runbook.md) | Backup, restore, deploy, rollback |
| [docs/changelog.md](docs/changelog.md) | Log update |
| [docs/error-log.md](docs/error-log.md) | Log error dan temuan |
| [docs/upgrade-log.md](docs/upgrade-log.md) | Log upgrade |
| [docs/roadmap.md](docs/roadmap.md) | Rencana |

## Keamanan

- Tidak ada kredensial, salt, atau API key di repositori ini.
- File lokal (`wp-config.php`, `uploads/`, log, dump SQL) diabaikan lewat `.gitignore`.
- Laporkan kerentanan WordPress melalui https://hackerone.com/wordpress.
- Praktik hardening: [docs/security.md](docs/security.md).

## Lisensi

GPL-2.0-or-later, mengikuti WordPress. Hak cipta komponen bawaan (WordPress, Akismet, tema Twenty*, Ipsum) tetap milik masing-masing kontributornya.
