// `sqlx::migrate!` menyematkan isi folder migrations saat kompilasi; bangun ulang bila folder berubah.
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
