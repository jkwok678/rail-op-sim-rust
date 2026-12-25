//! Embeds the track art, so the app never needs the repository at run time.

use std::{env, error::Error, fmt::Write as _, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let folder = manifest.join("../../assets/graphics").canonicalize()?;
    println!("cargo::rerun-if-changed={}", folder.display());

    let mut files = Vec::new();
    for entry in fs::read_dir(&folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "svg") {
            files.push(path);
        }
    }
    files.sort();

    let mut source = String::from("static ART_FILES: &[(&str, &str)] = &[\n");
    for path in files {
        let name = path.file_name().and_then(|name| name.to_str());
        let (Some(name), Some(full)) = (name, path.to_str()) else {
            return Err(format!("art file name is not UTF-8: {}", path.display()).into());
        };
        writeln!(source, "    ({name:?}, include_str!({full:?})),")?;
    }
    source.push_str("];\n");
    fs::write(
        PathBuf::from(env::var("OUT_DIR")?).join("art_files.rs"),
        source,
    )?;
    Ok(())
}
