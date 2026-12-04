//! Explicitly rebuild both product-local Forever appearance caches for staging.
use std::path::Path;

fn main() {
    let root = std::env::args_os()
        .nth(1)
        .expect("Forever DB2 directory required");
    if let Err(error) = import_appearance_caches(Path::new(&root)) {
        eprintln!("failed to import Forever appearance caches: {error}");
        std::process::exit(1);
    }
}

fn import_appearance_caches(root: &Path) -> Result<(), String> {
    use game_engine_core::{char_texture_cache, customization_cache};
    let customization = customization_cache::import_forever_customization_cache(root)?;
    println!("wrote {}", customization.display());
    let texture = char_texture_cache::import_forever_char_texture_cache(root)?;
    println!("wrote {}", texture.display());
    Ok(())
}
