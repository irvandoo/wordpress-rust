# Dokumentasi Proyek "wordpress rust"

Folder ini mendokumentasikan hasil deepscan proyek pada 2026-12-12.

## Ringkasan
- **Apa ini:** instalasi **WordPress 7.2 resmi** dari wordpress.org (`$wp_version = '7.2'`, `$wp_db_version = 64486`).
- **Keaslian:** 4.127 file core dicocokkan dengan checksum resmi `api.wordpress.org` (locale en_US). Hasilnya 0 file berubah, 0 file hilang, 0 file tambahan di luar `wp-content`.
- **Rust:** **tidak ada** kode Rust (tidak ada `Cargo.toml`, `.rs`, `.wasm`). Kata "rust" di nama folder tidak terkait kode. Satu-satunya "rust" adalah gaya warna `wp-content/themes/twentytwentyfour/styles/rust.json`.
- **Status:** belum terinstal (tidak ada `wp-config.php`), tanpa git, tanpa tes otomatis.
- **Isi `wp-content`:** plugin Akismet 5.7.2 dan `hello.php`; tema `ipsum` 1.0, `twentytwentyfive` 1.6, `twentytwentyfour` 1.7, `twentytwentythree` 1.8.

## Indeks
| Dokumen | Isi |
|---|---|
| [features.md](features.md) | Fitur core, admin, editor, tema, plugin |
| [stack.md](stack.md) | Bahasa, versi, dependensi, toolchain |
| [architecture.md](architecture.md) | Struktur direktori, alur boot dan request |
| [setup-and-install.md](setup-and-install.md) | Instalasi lokal Laragon dan build CSS tema |
| [themes.md](themes.md) | Detail tema, terutama Ipsum |
| [plugins.md](plugins.md) | Akismet dan Hello Dolly |
| [security.md](security.md) | Hasil audit dan hardening |
| [testing.md](testing.md) | Status tes |
| [changelog.md](changelog.md) | Log update |
| [error-log.md](error-log.md) | Log error dan temuan |
| [upgrade-log.md](upgrade-log.md) | Log upgrade |
| [progress-log.md](progress-log.md) | Log progres dan checkpoint |
| [rust-cms.md](rust-cms.md) | CMS Rust: stack, status, installer |
| [environment.md](environment.md) | Versi PHP/MySQL/Node, konfigurasi `wp-config` |
| [decisions.md](decisions.md) | Catatan keputusan dan alasannya |
| [customizations.md](customizations.md) | Kustomisasi di luar bawaan |
| [inventory.md](inventory.md) | Inventaris tema, plugin, konten, akun |
| [runbook.md](runbook.md) | Backup, restore, deploy, rollback |
| [troubleshooting.md](troubleshooting.md) | Gejala dan solusi |
| [glossary.md](glossary.md) | Istilah |
| [contributing.md](contributing.md) | Aturan kerja, git, gaya kode |
| [roadmap.md](roadmap.md) | Rencana dan prioritas |
| [seo-performance.md](seo-performance.md) | SEO dan performa |

## Aturan
Jangan ubah file core WordPress. Kustomisasi lewat tema anak, plugin, atau `wp-config.php`.
