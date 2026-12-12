# Catatan keputusan (ADR ringkas)

Format: ID, tanggal, keputusan, alasan, alternatif, status. Tambah entri baru di bawah.

| ID | Tanggal | Keputusan | Alasan | Alternatif | Status |
|---|---|---|---|---|---|
| D-001 | 2026-12-12 | Core WordPress tidak diubah; kustomisasi lewat tema anak/plugin/`wp-config.php` | Core 7.2 terverifikasi asli; upgrade tetap aman | Edit core langsung | Diterima |
| D-002 | 2026-12-12 | Dokumentasi disimpan di `docs/` dalam Markdown berbahasa Indonesia | Mudah dibaca dan dilacak di git | Wiki eksternal | Diterima |
| D-003 | 2026-12-12 | Tema aktif: **belum diputuskan** | Perlu pilihan pemilik (Ipsum disarankan untuk blog) | TT23/24/25 | Terbuka |
| D-004 | 2026-12-12 | Tidak ada komponen Rust | Folder bernama "rust" tapi tanpa kode Rust; pemilik memilih audit WordPress saja | Menambah modul Rust | Diterima |

## Template
```
| D-00X | tanggal | keputusan | alasan | alternatif | status |
```
