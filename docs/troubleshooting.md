# Pemecahan masalah

| Gejala | Penyebab umum | Solusi |
|---|---|---|
| Diarahkan ke `setup-config.php` | `wp-config.php` belum ada | Jalankan instalasi ([setup-and-install.md](setup-and-install.md)) |
| "Error establishing a database connection" | Kredensial/host DB salah, MySQL mati | Cek `wp-config.php`, nyalakan MySQL di Laragon |
| Layar putih | Error PHP | Aktifkan `WP_DEBUG_LOG`, baca `wp-content/debug.log` |
| Permalink 404 | Rewrite belum aktif | Simpan ulang Pengaturan > Permalink; cek `mod_rewrite` |
| Upload gagal | Batas `upload_max_filesize`/`post_max_size` | Naikkan di `php.ini`, restart server |
| `npm run build` gagal "Unsupported engine" | Node < 24.18 | Perbarui Node (terdeteksi 24.16.0) atau jalankan dengan `--engine-strict=false` |
| `npm` error modul tidak ada | `node_modules` belum ada | `npm ci` di folder tema |
| Email tidak terkirim lokal | Tidak ada SMTP | Arahkan ke Mailpit (tersedia di Laragon) |

Tambahkan masalah baru di sini setelah dicatat di [error-log.md](error-log.md).
