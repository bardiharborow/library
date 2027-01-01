//! Regenerates the committed schema: `cargo run -p bibframe_diesel_codegen`.

fn main() -> std::io::Result<()> {
    for (path, contents) in bibframe_diesel_codegen::render() {
        std::fs::create_dir_all(path.parent().expect("output paths have a parent"))?;
        std::fs::write(&path, contents)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
