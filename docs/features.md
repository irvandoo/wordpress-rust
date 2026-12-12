# Fitur

## Core (WordPress 7.2)
- **Konten:** post, halaman, media, komentar, taksonomi, menu navigasi, tautan (`wp-admin/edit.php`, `post.php`, `upload.php`, `nav-menus.php`).
- **Editor blok (Gutenberg) dan Site Editor:** `wp-admin/site-editor.php`, `wp-includes/blocks/`, `block-patterns/`, `block-bindings/`, `style-engine/`, perpustakaan font (`font-library.php`).
- **Interactivity API:** `wp-includes/interactivity-api/`.
- **HTML API:** `wp-includes/html-api/` (parser/prosesor HTML).
- **Abilities API:** `wp-includes/abilities-api/` (registry dan kategori "ability" yang bisa dipanggil agen).
- **AI Client:** `wp-includes/ai-client/` dan `php-ai-client/`; halaman `options-connectors.php` untuk koneksi/konektor.
- **REST API:** `wp-includes/rest-api/` (server, request/response, endpoint, fields, search).
- **Pengguna dan keamanan:** peran/capability, application passwords, privasi (`export-personal-data.php`, `erase-personal-data.php`, `privacy.php`), Site Health.
- **Multisite:** `wp-admin/network/`, `ms-*.php`, `wp-signup.php`, `wp-activate.php`.
- **Lain-lain:** WP-Cron (`wp-cron.php`), XML-RPC (`xmlrpc.php`), feed (SimplePie), sitemap, oEmbed, kirim email (PHPMailer), upgrader (`update-core.php`, `plugin-install.php`, `theme-install.php`), Customizer (`customize.php`), widget.

## Tema
Semua tema adalah **block theme** (`theme.json`, `templates/`, `parts/`, `patterns/`). Lihat [themes.md](themes.md).

## Plugin
- **Akismet:** anti-spam komentar, REST API, WP-CLI, dan Abilities (comment-check, get-stats). Lihat [plugins.md](plugins.md).
- **Hello Dolly:** plugin demo.
