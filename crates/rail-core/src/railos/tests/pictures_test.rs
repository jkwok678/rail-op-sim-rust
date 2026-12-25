use super::super::{RailosImageFile, convert_railos_railway};
use super::builders::{ActiveInput, PictureInput, RlyParts, build_rly};

fn png_file_with(width: u32, height: u32, seed: u8, size: usize) -> Vec<u8> {
    let mut bytes = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend(13_u32.to_be_bytes());
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.push(seed);
    bytes.resize(size, 0);
    bytes
}

const MB: usize = 1024 * 1024;
const AGAIN: &str =
    "To include them, import again and pick all the image files along with the railway.";

fn image(name: &str, seed: u8, size: usize) -> RailosImageFile {
    RailosImageFile {
        name: name.to_owned(),
        bytes: png_file_with(16, 16, seed, size),
    }
}

fn logo() -> RailosImageFile {
    image("logo.png", 1, 34)
}

fn plan() -> RailosImageFile {
    image("plan.png", 2, 34)
}

fn two() -> Vec<PictureInput> {
    vec![
        PictureInput::simple("logo.png"),
        PictureInput::simple("plan.png"),
    ]
}

struct Converted {
    warnings: Vec<String>,
    names: Vec<String>,
    places: Vec<(f64, f64)>,
    image_count: usize,
}

fn convert(graphics: Vec<PictureInput>, files: &[RailosImageFile]) -> Converted {
    let rly = build_rly(&RlyParts {
        active: vec![ActiveInput::simple(0, 1, 0, 0)],
        graphics,
        ..Default::default()
    });
    let result = convert_railos_railway(&rly, files).unwrap();
    assert_eq!(result.map.total_track(), 1);
    let names = result
        .map
        .pictures()
        .map(|(_, p)| p.image().name().to_owned())
        .collect();
    let places = result
        .map
        .pictures()
        .map(|(_, p)| (p.location_x(), p.location_y()))
        .collect();
    let image_count = result.map.picture_images().len();
    Converted {
        warnings: result.warnings,
        names,
        places,
        image_count,
    }
}

#[test]
fn pictures_come_in_without_warnings_when_all_picked() {
    let Converted {
        warnings, names, ..
    } = convert(two(), &[plan(), logo()]);
    assert_eq!(names, vec!["logo.png", "plan.png"]);
    assert!(warnings.is_empty());
}

#[test]
fn pictures_keep_their_place_from_cell_corner_and_down() {
    let pics = vec![
        PictureInput {
            file: "logo.png".to_owned(),
            h: 0,
            v: 0,
        },
        PictureInput {
            file: "logo.png".to_owned(),
            h: 16,
            v: 32,
        },
        PictureInput {
            file: "logo.png".to_owned(),
            h: -8,
            v: -24,
        },
    ];
    let Converted {
        places,
        image_count,
        ..
    } = convert(pics, &[logo()]);
    assert_eq!(places, vec![(-0.5, 0.5), (0.5, -1.5), (-1.0, 2.0)]);
    assert_eq!(image_count, 1);
}

#[test]
fn warns_when_some_or_no_pictures_picked() {
    let Converted {
        warnings, names, ..
    } = convert(two(), &[plan()]);
    assert_eq!(names, vec!["plan.png"]);
    assert_eq!(
        warnings,
        vec![format!("Pictures left out: “logo.png”. {AGAIN}")]
    );

    let mut doubled = two();
    doubled.extend(two());
    let Converted { warnings, .. } = convert(doubled, &[]);
    assert_eq!(
        warnings,
        vec![format!(
            "Pictures left out: “logo.png”, “plan.png”. {AGAIN}"
        )]
    );
}

#[test]
fn matches_picture_names_case_folder_and_accent_insensitively() {
    let cases = [
        ("LOGO.PNG", "logo.png"),
        ("Graphics\\Logo.png", "logo.png"),
        ("../graphics/logo.png", "LOGO.png"),
        ("Caf\u{00e9}.png", "cafe\u{0301}.png"),
    ];
    for (stored, name) in cases {
        let Converted {
            warnings, names, ..
        } = convert(vec![PictureInput::simple(stored)], &[image(name, 0, 34)]);
        assert_eq!(names, vec![name], "{stored} vs {name}");
        assert!(warnings.is_empty(), "{stored} vs {name}: {warnings:?}");
    }
}

#[test]
fn names_missing_picture_without_folder() {
    let Converted { warnings, .. } =
        convert(vec![PictureInput::simple("C:\\Graphics\\Logo.png")], &[]);
    assert_eq!(
        warnings,
        vec![format!("Pictures left out: “Logo.png”. {AGAIN}")]
    );
}

#[test]
fn says_why_image_was_refused_once_and_keeps_others() {
    let mut pics = two();
    pics.push(PictureInput::simple("logo.png"));
    let bad = RailosImageFile {
        name: "logo.png".to_owned(),
        bytes: vec![0; 20],
    };
    let Converted {
        warnings, names, ..
    } = convert(pics, &[bad, plan()]);
    assert_eq!(names, vec!["plan.png"]);
    assert_eq!(
        warnings,
        vec![
            "The picture “logo.png” is not a BMP, GIF, JPEG or PNG image.".to_owned(),
            format!("Pictures left out: “logo.png”. {AGAIN}"),
        ]
    );
}

#[test]
fn leaves_out_image_over_total_limit_and_keeps_smaller_one_after_it() {
    let mut files: Vec<RailosImageFile> = (1u8..=6)
        .map(|seed| {
            let size = if seed == 5 { 2 * MB - 100 } else { 2 * MB };
            image(&format!("{seed}.png"), seed, size)
        })
        .collect();
    files.push(image("logo.png", 7, 34));
    let pics: Vec<PictureInput> = files
        .iter()
        .map(|f| PictureInput::simple(&f.name))
        .collect();
    let Converted {
        warnings, names, ..
    } = convert(pics, &files);
    assert_eq!(
        names,
        vec!["1.png", "2.png", "3.png", "4.png", "5.png", "logo.png"]
    );
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("“6.png” takes the railway over 10 MB"));
    assert_eq!(warnings[1], format!("Pictures left out: “6.png”. {AGAIN}"));
}

#[test]
fn warns_about_unused_image_files() {
    let Converted { warnings, .. } =
        convert(vec![PictureInput::simple("logo.png")], &[logo(), plan()]);
    assert_eq!(
        warnings,
        vec!["Image files this railway does not use: “plan.png”."]
    );
}
