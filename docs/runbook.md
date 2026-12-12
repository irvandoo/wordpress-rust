# Runbook operasional

## Backup
1. Database: `mysqldump -u USER -p NAMA_DB > backup-YYYYMMDD.sql` (atau HeidiSQL > Export).
2. File: salin seluruh folder (minimal `wp-content` dan `wp-config.php`).
3. Simpan di luar folder proyek; catat lokasi dan tanggal di [environment.md](environment.md).

## Restore
1. Buat DB kosong, impor `.sql`.
2. Kembalikan file; pastikan kredensial di `wp-config.php` benar.
3. Bila domain berbeda: `wp search-replace 'lama' 'baru' --skip-columns=guid`.

## Upgrade
Ikuti [upgrade-log.md](upgrade-log.md): backup, update, `wp core verify-checksums`, uji, catat.

## Deploy ke produksi
1. Set `WP_DEBUG` false, `WP_ENVIRONMENT_TYPE` production, aktifkan HTTPS.
2. Blokir eksekusi PHP di `wp-content/uploads`.
3. Uji login, halaman utama, komentar, dan form.
4. Catat di [changelog.md](changelog.md).

## Rollback
Pulihkan backup DB dan file terakhir (lihat Restore), lalu catat penyebab di [error-log.md](error-log.md).

## Bersihkan cache
Plugin cache (bila ada), `wp cache flush`, `wp transient delete --all`, dan cache browser/CDN.

## Build CSS tema Ipsum
Lihat [setup-and-install.md](setup-and-install.md). Perhatikan syarat Node >= 24.18.
