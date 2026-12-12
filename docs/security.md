# Keamanan (audit 2026-12-12)

## Hasil
- **Integritas core:** 4.127 file cocok dengan checksum resmi WordPress 7.2 (en_US). Tidak ada modifikasi atau file asing di luar `wp-content`.
- **`wp-content`:** tidak ada `eval(base64`, `shell_exec`, `passthru(`, `create_function`; tidak ada folder `uploads/` maupun `mu-plugins/`.
- **Ability Ipsum:** butuh `edit_theme_options`, read-only.
- Audit mendalam kode plugin/tema di luar pola di atas belum dilakukan.

## Rekomendasi hardening (saat instalasi)
1. Gunakan salt unik, prefix tabel non-default, `DISALLOW_FILE_EDIT`, dan `WP_DEBUG` false di produksi.
2. Hapus `readme.html`, `license.txt`, dan plugin `hello.php` bila tidak perlu; batasi `xmlrpc.php` bila tidak dipakai.
3. Buat `.htaccess`/aturan server untuk melarang eksekusi PHP di `wp-content/uploads`.
4. Pasang HTTPS dan akun admin dengan kata sandi kuat.
5. Verifikasi ulang checksum setelah tiap upgrade: `wp core verify-checksums` (WP-CLI).
