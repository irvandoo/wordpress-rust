# Arsitektur

## Struktur direktori
```
wordpress rust/
├─ index.php, wp-blog-header.php, wp-load.php, wp-settings.php   # bootstrap front-end
├─ wp-login.php, wp-signup.php, wp-activate.php, wp-mail.php,
│  wp-cron.php, xmlrpc.php, wp-comments-post.php, wp-trackback.php,
│  wp-links-opml.php, wp-config-sample.php, readme.html, license.txt
├─ wp-admin/      # layar admin, includes/ (upgrader, list tables), network/, user/, maint/
├─ wp-includes/   # library core: class-wp-*.php, rest-api, blocks, html-api,
│                 # interactivity-api, abilities-api, ai-client, php-ai-client,
│                 # style-engine, block-bindings, customize, sitemaps, + library pihak ketiga
├─ wp-content/
│  ├─ plugins/    # akismet, hello.php
│  └─ themes/     # ipsum, twentytwentythree/four/five
└─ docs/          # dokumentasi ini
```

## Alur request front-end
```mermaid
flowchart LR
A[index.php] --> B[wp-blog-header.php] --> C[wp-load.php]
C -->|cari| D[wp-config.php]
C --> E[wp-settings.php]
E --> F[muat core, plugin, tema]
F --> G[wp query] --> H[template-loader / block template]
```
- `wp-load.php` mencari `wp-config.php`. Karena belum ada, WordPress mengarahkan ke `wp-admin/setup-config.php`.
- `wp-settings.php` memuat class core, plugin aktif, lalu tema, dan menjalankan hook (`plugins_loaded`, `init`, `wp_loaded`).
- Tema blok: template `.html` dirender oleh block template loader.

## Sistem hook
Aksi dan filter (`class-wp-hook.php`, `plugin.php`) adalah titik ekstensi utama bagi plugin dan tema.

## Admin
Semua halaman admin lewat `wp-admin/admin.php` (auth, menu, hook), AJAX lewat `admin-ajax.php`, form lewat `admin-post.php`.

## Arsitektur tema Ipsum
"Pattern adalah sumber kebenaran": `templates/*.html` dan `parts/*.html` hanya satu baris yang mendelegasikan ke `patterns/*.php`. Lihat [themes.md](themes.md).
