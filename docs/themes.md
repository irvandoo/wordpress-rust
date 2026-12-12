# Tema

| Tema | Versi | PHP min | Catatan |
|---|---|---|---|
| Ipsum | 1.0 | 7.4 | Tema blok berfokus blog; punya `AGENTS.md`, `DESIGN.md`, ability `ipsum/get-design-guide` |
| Twenty Twenty-Five | 1.6 | 7.2 | Pola untuk landing/portofolio; ada `package.json` |
| Twenty Twenty-Four | 1.7 | 7.0 | Fleksibel; ada `styles/rust.json` |
| Twenty Twenty-Three | 1.8 | 5.6 | Sepuluh variasi gaya |

## Ipsum (rinci)
- `theme.json`: pengaturan global, font, `customTemplates`, gaya per blok.
- `style.css` dan `style.min.css` (hasil build, jangan diedit), `assets/css/editor-style.css`.
- `templates/` (404, archive, archive-sidebar, index, index-sidebar, page, page-no-title, page-sidebar, search, single, single-sidebar) dan `parts/` (header, header-collapsed, header-sticky, footer, footer-wide, navigation-overlay, search-bar, sidebar), semuanya delegasi satu baris ke pattern.
- `patterns/*.php` (sekitar 60): pola `hidden-*` untuk template/part, serta pola yang bisa disisipkan (hero, galeri, FAQ, CTA, arsip, footer, header, dll.).
- `styles/colors/` 7 variasi: blue-hour, sunrise, morning, high-noon, golden-hour, evening, after-hours. `styles/typography/` 5: archivo, archivo-condensed, besley, jetbrains-mono, stix-two-text. `styles/blocks/` 4: crop-contents, display, dot-separator, plain-on-color.
- `functions.php`: stylesheet, block binding CTA komentar, tipe template sidebar, gaya blok; memuat `inc/abilities.php`.
- `inc/abilities.php`: mendaftarkan ability `ipsum/get-design-guide` (read-only, idempoten, butuh capability `edit_theme_options`) lewat `wp_register_ability`.
- Aturan: gunakan token desain (`var(--wp--preset--color--*)`), text domain `ipsum`, standar kode WordPress, jangan format ulang markup blok.
