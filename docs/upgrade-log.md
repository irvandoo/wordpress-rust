# Log upgrade
| Tanggal | Komponen | Dari | Ke | Tanggal backup | verify-checksums | Hasil uji | Catatan |
|---|---|---|---|---|---|---|---|
| 2026-12-12 | WordPress core | - | 7.2 | n/a (belum ada instalasi) | valid (4.127 file, via API resmi) | n/a | Kondisi awal terdeteksi |

## Cara upgrade
1. Backup DB dan folder.
2. Lewat admin: Dasbor > Pembaruan, atau `wp core update` (WP-CLI).
3. Verifikasi: `wp core verify-checksums`.
4. Catat di tabel ini dan di [changelog.md](changelog.md).
