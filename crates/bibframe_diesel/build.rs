fn main() {
    // `embed_migrations!` does not notice new migration directories by itself.
    println!("cargo:rerun-if-changed=migrations");
}
