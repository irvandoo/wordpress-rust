# Setup dan instalasi lokal

1. Pastikan Laragon berjalan (Apache/Nginx, MySQL/MariaDB, PHP >= 7.4 dengan ekstensi `json`, `hash`, disarankan `mysqli`, `curl`, `mbstring`, `gd`/`imagick`).
2. Buat database kosong, misal `wordpress_rust`.
3. Buka `http://wordpress-rust.test` (Laragon auto-vhost) atau `http://localhost/wordpress rust/`. WordPress akan membuka `wp-admin/setup-config.php`.
4. Isi nama DB, user, password, host, prefix. Atau salin `wp-config-sample.php` ke `wp-config.php` secara manual dan isi salt dari https://api.wordpress.org/secret-key/1.1/salt/.
5. Jalankan `wp-admin/install.php` (judul situs, admin, email).
6. Aktifkan tema (misal Ipsum) di Tampilan > Tema.

## Build CSS tema Ipsum (opsional, hanya bila `style.css` diubah)
```
cd wp-content/themes/ipsum
npm ci
npm run build    # menghasilkan style.min.css (jangan diedit manual)
```
`npm run watch` untuk mode pantau. Butuh Node >= 24.18 dan npm >= 11.16.

## Catatan
Folder bernama dengan spasi ("wordpress rust") bisa mengganggu URL dan tool CLI. Pertimbangkan nama tanpa spasi.
