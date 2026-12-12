# Panduan kontribusi

## Aturan umum
- Jangan edit core; kustomisasi lewat tema anak/plugin ([customizations.md](customizations.md)).
- Setiap perubahan: satu baris di [changelog.md](changelog.md) (tanggal, apa, mengapa, oleh siapa).
- Keputusan penting masuk [decisions.md](decisions.md); error masuk [error-log.md](error-log.md).

## Git (disarankan)
- `git init` di root proyek; commit awal = kondisi bawaan terverifikasi.
- Pesan commit: `jenis: ringkasan` (feat, fix, docs, chore). Satu perubahan per commit.
- `.gitignore`: `wp-config.php`, `wp-content/uploads/`, `node_modules/`, `*.log`.

## Gaya kode
Ikuti WordPress Coding Standards (tab, docblock). Untuk Ipsum, baca `AGENTS.md` dan `DESIGN.md` di tema.

## Dokumen
Markdown, satu paragraf satu baris, tiap file memuat "terakhir diperbarui". Jangan menyalin dokumentasi resmi; tautkan ke https://developer.wordpress.org.
