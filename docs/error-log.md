# Log error dan temuan
| ID | Tanggal | Temuan | Dampak | Penyebab | Solusi | Pencegahan | Status | Ref changelog |
|---|---|---|---|---|---|---|---|---|
| E-001 | 2026-12-12 | Tidak ada `wp-config.php` | Situs belum bisa jalan; diarahkan ke setup-config | Belum dianalisis | - | - | Terbuka (instalasi belum dilakukan) | - |
| E-002 | 2026-12-12 | Nama folder "wordpress rust" mengandung spasi dan "rust", padahal tidak ada Rust | Potensi salah paham, URL bermasalah | Belum dianalisis | - | - | Informasi | - |
| E-003 | 2026-12-12 | `node_modules` belum terpasang di tema Ipsum/TT25 | `npm run build` gagal sampai `npm ci` | Belum dianalisis | - | - | Terbuka (hanya bila perlu build) | - |
| E-004 | 2026-12-12 | Tidak ada `languages/` | Hanya bahasa Inggris | Belum dianalisis | - | - | Informasi | - |
| E-005 | 2026-12-12 | Tidak ada git dan tes | Tanpa riwayat/regresi | Proyek diunduh tanpa git | `git init` | Pakai git dan tes | Terbuka | - |
| E-006 | 2026-12-12 | Node 24.16.0 terpasang, tema Ipsum butuh >= 24.18.0 | `npm ci`/`npm run build` bisa ditolak | Versi Node lama | Perbarui Node | Cek `engines` sebelum build | Terbuka | - |
| E-007 | 2026-12-12 | `.gitignore` memuat `*.sql`, sehingga `rust/crates/db/migrations/*.sql` tidak ter-commit | CI GitHub gagal; clone baru tidak bisa build | Aturan ignore untuk dump database terlalu luas | Tambah `!rust/crates/db/migrations/*.sql` | Uji build dari clone bersih sebelum push | Selesai | 2026-12-12 |
| E-008 | 2026-12-12 | Engine Docker Desktop berhenti saat `docker build` | Image belum terverifikasi | Diduga memori habis | Ulangi build saat memori cukup | - | Terbuka | - |

Format: tambahkan baris baru untuk tiap error runtime (salin pesan dari `wp-content/debug.log` bila `WP_DEBUG_LOG` aktif).
