//! Every railway in the repository loads, saves and loads again unchanged.

// why: the lints let test helpers unwrap only inside a test module.
#[cfg(test)]
mod tests {
    use std::path::Path;

    use rail_core::map::{RailMap, SerializedMap};

    const FILES: [&str; 5] = [
        "scenarios/llandudno-junction/railway.yaml",
        "scenarios/passing-loop/railway.yaml",
        "scenarios/tutorial/railway.yaml",
        "test-data/Lea Valley.railway.yaml",
        "test-data/GB-Midland-Main-Line-South/railway.yaml",
    ];

    #[test]
    fn every_railway_survives_a_save() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for file in FILES {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            let original = SerializedMap::parse(&text).unwrap();
            let map = RailMap::from_serialized(&original).unwrap();
            let saved = map.to_yaml().unwrap();
            // why: nothing in these files is stale, so loading must not drop a thing.
            assert_eq!(map.to_serialized(), original, "{file}");
            assert_eq!(SerializedMap::parse(&saved).unwrap(), original, "{file}");
            assert_eq!(
                RailMap::from_yaml(&saved).unwrap().to_yaml().unwrap(),
                saved,
                "{file}"
            );
        }
    }
}
