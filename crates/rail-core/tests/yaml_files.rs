//! Every YAML file in the repository, and awkward values, survive being written and read.

// why: the lints let test helpers unwrap only inside a test module.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use proptest::prelude::*;
    use rail_core::yaml::{from_str, to_string};
    use serde_json::{Value, json};

    fn yaml_files(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                yaml_files(&path, found);
            } else if path
                .extension()
                .is_some_and(|extension| extension == "yaml")
            {
                found.push(path);
            }
        }
    }

    const AWKWARD: &[&str] = &[
        "1A01",
        "0123",
        "1e5",
        "1.5",
        "16",
        "-0",
        "+1",
        ".5",
        "5.",
        "0x1F",
        "0o7",
        "0b11",
        "1_000",
        ".inf",
        "-.Inf",
        ".nan",
        "nan",
        "inf",
        "infinity",
        "yes",
        "no",
        "on",
        "off",
        "y",
        "n",
        "true",
        "False",
        "06:00",
        "1:02:03",
        "2024-01-01",
        "null",
        "Null",
        "~",
        "",
        " ",
        " lead",
        "trail ",
        "\ttab\t",
        "#",
        "a #b",
        "a#b",
        "# c",
        ": ",
        "a: b",
        "a:",
        "-",
        "- a",
        "? a",
        "|",
        ">",
        "&a",
        "*a",
        "!t",
        "%",
        "@",
        "`",
        "'",
        "\"",
        "a'b\"c",
        "[1]",
        "{a}",
        "a, b",
        "<<",
        "=",
        "---",
        "... x",
        "two\nlines",
        "ends\n",
        "ends\n\n",
        "\n",
        "  indented\nnot",
        "a\r\nb",
        "back\\slash",
        "🚂 train",
        "é“”",
        "\u{85}\u{2028}\u{2029}\u{feff}",
        "\u{0}\u{1}\u{7f}\u{9b}",
    ];

    /// why: set to a folder to have the files written there, for another YAML library to read.
    fn keep(name: &str, contents: &str) {
        if let Some(folder) = std::env::var_os("YAML_OUT") {
            std::fs::write(Path::new(&folder).join(name), contents).unwrap();
        }
    }

    fn round_trip(value: &Value) -> String {
        let text = to_string(value).unwrap();
        assert_eq!(&from_str::<Value>(&text).unwrap(), value, "{text}");
        text
    }

    #[test]
    fn every_file_in_the_repository_is_unchanged_by_writing_it() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        yaml_files(&root.join("scenarios"), &mut files);
        yaml_files(&root.join("test-data"), &mut files);
        files.sort();
        assert!(files.len() >= 17, "{}", files.len());

        let mut index = String::new();
        for (number, path) in files.iter().enumerate() {
            let value: Value = from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            keep(&format!("{number}.yaml"), &round_trip(&value));
            index.push_str(&format!("{}\n", path.canonicalize().unwrap().display()));
        }
        keep("index.txt", &index);
    }

    #[test]
    fn awkward_strings_are_unchanged() {
        let keys: serde_json::Map<String, Value> = AWKWARD
            .iter()
            .map(|&text| (text.to_owned(), json!(text)))
            .collect();
        let value = json!({
            "list": AWKWARD,
            "keys": keys,
            "nested": [[{ "a": AWKWARD }]],
            "long": "word ".repeat(100),
        });
        keep("awkward.yaml", &round_trip(&value));
        keep("awkward.json", &value.to_string());
    }

    proptest! {
        #[test]
        fn any_strings_and_numbers_are_unchanged(
            strings in prop::collection::vec(any::<String>(), 0..8),
            tricky in prop::collection::vec("[-+.:_#'\" \n\t0-9a-zA-Z\\[\\]{},&*!|>%@?~=<]{0,12}", 0..16),
            bits in prop::collection::vec(any::<u64>(), 0..16),
        ) {
            let numbers: Vec<f64> = bits.into_iter().map(f64::from_bits).filter(|n| n.is_finite()).collect();
            let keys: std::collections::BTreeMap<&String, &String> =
                tricky.iter().zip(&tricky).collect();
            let written = (&strings, &tricky, &numbers, &keys);
            let text = to_string(&written).unwrap();
            type Read = (Vec<String>, Vec<String>, Vec<f64>, std::collections::BTreeMap<String, String>);
            let (read_strings, read_tricky, read_numbers, read_keys): Read = from_str(&text).unwrap();
            prop_assert_eq!(&read_strings, &strings, "{}", text);
            prop_assert_eq!(&read_tricky, &tricky, "{}", text);
            prop_assert_eq!(
                read_numbers.iter().map(|n| n.to_bits()).collect::<Vec<_>>(),
                numbers.iter().map(|n| n.to_bits()).collect::<Vec<_>>(),
                "{}", text
            );
            prop_assert_eq!(read_keys.len(), keys.len(), "{}", text);
            prop_assert!(read_keys.iter().all(|(k, v)| keys.get(k) == Some(&v)), "{}", text);
        }
    }
}
