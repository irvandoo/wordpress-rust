fn main() {
    // Bangun ulang saat berkas migrasi berubah (makro sqlx::migrate! menanamkannya saat kompilasi).
    println!("cargo:rerun-if-changed=migrations");
}
