//! Every timetable in the repository loads, saves and loads again unchanged.

// why: the lints let test helpers unwrap only inside a test module.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rail_core::timetable::Timetable;

    fn yaml_files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                yaml_files(&path, found);
            } else if path.extension().is_some_and(|e| e == "yaml") {
                found.push(path);
            }
        }
    }

    #[test]
    fn every_timetable_survives_a_save() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        yaml_files(&root.join("scenarios"), &mut files);
        yaml_files(&root.join("test-data"), &mut files);
        let mut checked = 0;
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            if !text.lines().any(|line| line.starts_with("services:")) {
                continue;
            }
            let original = Timetable::from_yaml(&text).unwrap();
            let saved = original.to_yaml().unwrap();
            assert_eq!(saved, text, "{}", file.display());
            assert_eq!(Timetable::from_yaml(&saved).unwrap(), original);
            checked += 1;
        }
        assert_eq!(checked, 12);
    }
}
