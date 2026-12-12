# Stack

| Lapisan | Detail | Sumber |
|---|---|---|
| CMS | WordPress 7.2, DB revision 64486 | `wp-includes/version.php` |
| PHP | minimum 7.4; ekstensi wajib `json`, `hash` | `version.php` |
| Database | MySQL minimum 5.5.5 (atau MariaDB setara) | `version.php` |
| Server lokal | Laragon (Windows), path `www/wordpress rust` | lingkungan |
| Library PHP bawaan | PHPMailer, Requests, SimplePie, sodium_compat, getID3, IXR, Text_Diff, pomo | `wp-includes/` |
| Frontend core | JS di `wp-includes/js/dist`, CSS di `wp-includes/css` | `wp-includes/` |
| Build tema Ipsum | Node >= 24.18, npm >= 11.16; postcss ^8.5.6, postcss-cli ^11.0.1, cssnano ^7.1.2, `@wordpress/browserslist-config` ^6.34.0 | `themes/ipsum/package.json` |
| Build TT25 | package.json serupa | `themes/twentytwentyfive/package.json` |
| Font | self-hosted woff2 (Inter, Manrope, JetBrains Mono, STIX Two Text, Besley, Archivo, Archivo Condensed) | `themes/ipsum/assets/fonts` |

Komposisi file (~4.100): PHP 1.684, CSS 974, JS 666, JSON 192, SVG 177, sisanya gambar/font.
Tidak ada Rust, composer proyek, Makefile, atau phpunit.xml.
