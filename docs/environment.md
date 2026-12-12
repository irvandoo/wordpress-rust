# Lingkungan

_Terakhir diperbarui: 2026-12-12 oleh Irvando (terdeteksi dari folder Laragon, bukan dari server yang berjalan)._

| Komponen | Nilai terdeteksi | Catatan |
|---|---|---|
| Laragon | `D:\installed\dev\laragon` | Root web: `www\wordpress rust` |
| PHP terpasang | 8.3.30, 8.3.33, 8.5.11 (Win32 x64) | Versi aktif: **isi** (cek menu Laragon). Min WP: 7.4 |
| MySQL terpasang | 8.4.3, 9.7.2 | Versi aktif: **isi**. Min WP: 5.5.5 |
| Web server | Apache 2.4.68/2.4.69, Nginx 1.28.2/1.30.5 | Aktif: **isi** |
| Node.js | 24.16.0 | **Di bawah syarat tema Ipsum (>= 24.18.0)**, lihat [error-log.md](error-log.md) E-006 |
| npm | 12.2.2 | Memenuhi syarat (>= 11.16) |
| Alat lain | Composer, Git, HeidiSQL, Mailpit, Redis, Memcached, ngrok | Tersedia di Laragon |

## Isi sendiri (jangan taruh rahasia)
| Item | Nilai |
|---|---|
| Vhost/URL lokal | _belum diisi_ (mis. `wordpress-rust.test`) |
| Nama database | _belum diisi_ |
| Prefix tabel | _belum diisi_ |
| Lokasi backup | _belum diisi_ |
| Ekstensi PHP aktif | _belum diisi_ (perlu mysqli, curl, mbstring, gd/imagick, json, hash) |

## `wp-config.php` yang disarankan (tanpa nilai rahasia)
| Konstanta | Dev | Produksi |
|---|---|---|
| `WP_DEBUG` | true | false |
| `WP_DEBUG_LOG` | true | false |
| `SCRIPT_DEBUG` | opsional | false |
| `DISALLOW_FILE_EDIT` | true | true |
| `WP_MEMORY_LIMIT` | 256M | sesuai host |
| `WP_ENVIRONMENT_TYPE` | local | production |

## Rahasia
Password DB, salt, dan API key (Akismet) disimpan di password manager, **bukan** di docs atau git.
